package de.paulherter.swiftly

import androidx.compose.runtime.getValue
import androidx.compose.runtime.setValue

import de.paulherter.swiftly.rustcore.host.withOwnRedirects
import de.paulherter.swiftly.rustcore.seerrSessionSlot
import de.paulherter.swiftly.rustcore.seerrSessionTimeSlot
import de.paulherter.swiftly.rustcore.SecretException
import de.paulherter.swiftly.rustcore.host.AndroidSecretStore
import de.paulherter.swiftly.rustcore.host.GcmSealer
import de.paulherter.swiftly.rustcore.host.SharedStringPrefs
import de.paulherter.swiftly.rustcore.legacyOwnHeadersLoad
import de.paulherter.swiftly.rustcore.legacyOwnHeadersNames
import de.paulherter.swiftly.rustcore.legacyOwnHeadersRegistered
import de.paulherter.swiftly.rustcore.legacyOwnHeadersSet
import de.paulherter.swiftly.rustcore.legacyOwnHeadersStore
import android.app.Application
import android.content.Context
import android.os.Build
import de.paulherter.swiftly.shared.Texts
import kotlinx.coroutines.launch
import kotlinx.coroutines.flow.first
import coil3.request.crossfade
import kotlinx.coroutines.future.await
import java.io.File
import java.util.UUID

/**
 * **What the app needs once at startup:** strings, the package translations, and the core.
 * The core lives as long as the app, like `AppModel` on Apple.
 */
class SwiftlyApplication : Application(), coil3.SingletonImageLoader.Factory {
    /** The Rust core behind the moved `Kern` calls (Home, Library, Search, Detail, Series, download rules). */
    lateinit var rk: RustKern
        private set
    lateinit var store: Store
        private set
    lateinit var settings: Settings
        private set
    /** "Support Swiftly": records, the package's decision, and this build's way to say thanks. */
    lateinit var support: de.paulherter.swiftly.support.Support
        private set

    /** The looks (phone and tablet only; never started on TV). */
    lateinit var looks: de.paulherter.swiftly.support.Looks
        private set

    /**
     * The system asks for memory back (u9b-3). Drops what is rebuilt from the core or the server on the next visit: the
     * core's image memory, Coil's memory cache, the page caches below and the trickplay sheets. Disk caches stay.
     */
    /** Out to another app without an activity of ours in between: see `IconSwitchMoment`. */
    override fun startActivity(intent: android.content.Intent) {
        if (::looks.isInitialized && intent.component?.packageName != packageName) looks.iconMoment.onSentAway()
        super.startActivity(intent)
    }

    override fun onTrimMemory(level: Int) {
        super.onTrimMemory(level)
        val trim = memoryTrimFor(level)
        if (trim == MemoryTrim.NONE) return
        runCatching { rk.memoryWarning(trim.coreLevel) }
        trickplaySheets.clear()
        runCatching { coil3.SingletonImageLoader.get(this).memoryCache?.clear() }
        if (trim == MemoryTrim.FULL) {
            titleCache.clear(); seriesCache.clear(); episodesCache.clear(); peopleCache.clear(); peopleLater.clear()
            startRails = null
        }
    }

    /** Counts sign-outs; the activity then returns to server selection. */
    val signedOut = androidx.compose.runtime.mutableIntStateOf(0)
    /** Counts account switches (`AppModel.accountSwitch`); the main view rebuilds. */
    val accountSwitch = androidx.compose.runtime.mutableIntStateOf(0)
    private val run = kotlinx.coroutines.MainScope()
    /** For actions that outlive their view, e.g. a tile menu that closes before the server answers. */
    val applicationRun: kotlinx.coroutines.CoroutineScope get() = run

    /**
     * **The most recently loaded home rows.** Compose tears a page down on section change; without
     * this state the home page was empty for a second on return. iOS keeps the same state in `MainView`.
     */
    var startRails: List<Rail>? = null
    /** When the home page was last loaded, for the refresh on return. */
    var startLoaded = 0L
    /** The settings the rows in `startRails` were built with (`startKey`); other settings mean they are not current. */
    var startKey = ""

    /** One state per kind, like the models in `MainView` that survive section changes. */
    val libraries = mutableMapOf<String, LibraryState>()

    /** The last state per title; returning from a deeper page would otherwise rebuild from scratch. */
    val titleCache = mutableMapOf<String, Title>()

    /**
     * **Counterpart to `SeriesCache`.** Only so the way back is not empty, not a source of truth
     * for watch state: the page always reloads over it. Keyed by target (series or episode);
     * episodes hang off the season.
     */
    val seriesCache = mutableMapOf<String, Series>()
    val episodesCache = mutableMapOf<String, List<Episode>>()
    val peopleCache = mutableMapOf<String, PeopleState>()
    internal val peopleLater = mutableMapOf<String, PersonLater>()

    /** Decoded trickplay sheets of the playing title (u9b-2): bounded by bytes, dropped on memory pressure. */
    val trickplaySheets = ByteBudgetCache<Int, android.graphics.Bitmap>(TRICKPLAY_BUDGET_BYTES) { it.allocationByteCount.toLong() }

    /** The open selection sheet. It sits above the bar, so the app holds it, not the page. */
    val sheet = androidx.compose.runtime.mutableStateOf<SheetRequest?>(null)
    /** Home has its answer and no error over it: only then the gift and "What's new" may come (they covered the error page's button, F-225). */
    val homeStands = androidx.compose.runtime.mutableStateOf(false)
    /** Debug builds only (`testOpen` launch extra, proof runs): a page to open cold once the account is there, and whether its request sheet opens by itself (`testSheet`). */
    val debugOpen = androidx.compose.runtime.mutableStateOf<Destination?>(null)
    var debugSheet = false

    /** What is currently playing. The player sits above all pages, below the sheet. */
    internal val playSlot = PlaySlot()
    val play get() = playSlot.play


    /**
     * Counts finished playbacks, **only once the stop report has gone through** (mirrors
     * `AppModel.playbackEnded`). Reloading on close asks before the server knows the position and
     * gets the state of the last tick. Pages with progress hang off this.
     */
    val playbackEnded = androidx.compose.runtime.mutableIntStateOf(0)
    /** Counts watch-state changes made from a tile menu (`AppModel.watchStateChanged`); pages refresh. */
    val watchStateChanged = androidx.compose.runtime.mutableIntStateOf(0)
    /**
     * Titles removed from "Continue watching" that the row hides at once, before the server has answered
     * (`HomeIntent::RemoveFromContinue` on the core's home: the row drops the tile, a refusal puts it back
     * with a hint). A refusal takes the id out again; a load that no longer lists it does too.
     */
    val continueHidden = androidx.compose.runtime.mutableStateOf<Set<String>>(emptySet())
    /** A short message above everything, as reported by a tile menu (`TileRequest.meldung`). */
    val message = androidx.compose.runtime.mutableStateOf<String?>(null)

    /**
     * Which request was already handed to `PlayerActivity`. **Not Compose state and not bound to an
     * activity:** if the main activity is rebuilt (rotation) while the player runs, its
     * `LaunchedEffect(play)` ran again and started the same episode a second time, visible only on
     * close because the old player clears `play` only then.
     */
    val playHandOver: PlayRequest? get() = playSlot.handedOver

    /**
     * **Title and position currently playing**, advanced by the tick. `PlayerActivity` stores them
     * in its saved state: if Android kills the process in the background, playback resumes on return
     * instead of silently falling back to the home page.
     */
    val playPoint: PlayRequest? get() = playSlot.point

    /** After a title is finished the rating prompt is due; the main activity asks and resets it. */
    val ratingDue = androidx.compose.runtime.mutableStateOf(false)

    /** Same for the one-time community hint (`Community` in the package). */
    val discordHintDue = androidx.compose.runtime.mutableStateOf(false)

    /** The URLs from the package; they are typed only there. */
    fun communityAddress(art: String): String = KernRules.communityAddress(art, VersionRow + " · Media3 1.9.4",
        (if (isTv) "Android TV " else "Android ") + android.os.Build.VERSION.RELEASE)

    /** Opens a URL in the browser. Does nothing on a TV without a browser, where the URL is shown to type in. */
    fun addressOpen(context: android.content.Context, address: String) {
        runCatching {
            context.startActivity(android.content.Intent(android.content.Intent.ACTION_VIEW, android.net.Uri.parse(address))
                .addFlags(android.content.Intent.FLAG_ACTIVITY_NEW_TASK))
        }
    }

    /**
     * Mirrors `AppModel.doneWatch`. **The rule lives in the package** (`Community.kickoff`):
     * a title counts from 90 % watched and over one minute; the third asks for a rating (once per
     * version), the fifth points to the community once, never both together.
     * Same keys as `UserDefaults` on iOS. TV never asks for a rating: there is no prompt, as on tvOS.
     */
    fun doneWatch(position: Double, duration: Double) {
        if (!KernRules.ratingCounts(position, duration)) return
        val done = (store.rememberValue("bewertungFertig")?.toIntOrNull() ?: 0) + 1
        store.remember("bewertungFertig", done.toString())
        when (nudgeNow(KernRules.communityTrigger(done.toLong(), store.rememberValue("bewertungFassung").orEmpty(), BuildConfigVersion,
                                       store.rememberValue("discordHinweisGezeigt") == "1", !isTv), ratingDue.value)) {
            "bewertung" -> {
                store.remember("bewertungFassung", BuildConfigVersion)
                ratingDue.value = true
            }
            "discord" -> {
                // Mark as shown right away: better never than twice.
                store.remember("discordHinweisGezeigt", "1")
                discordHintDue.value = true
            }
        }
    }

    /** Is the player in the small window? Then the app shows where the film is underneath. */
    val smallWindow = androidx.compose.runtime.mutableStateOf(false)

    /** "Continue here": what is playing on another device of the same account. */
    val offerings = androidx.compose.runtime.mutableStateOf<List<Offering>>(emptyList())
    /** "Übergeben an …": the TVs a film can be handed to, from the same poll as [offerings] (`PlayOn.kt`). */
    val playTargets = androidx.compose.runtime.mutableStateOf<List<PlayOutputChoice>>(emptyList())
    /** The state of the first session of [offerings] (paused, place, length), asked every two seconds while the capsule stands. */
    val remoteLive = androidx.compose.runtime.mutableStateOf<RemoteLive?>(null)
    /** The play/pause state just asked for, until the next answer says it. */
    val remoteAsked = androidx.compose.runtime.mutableStateOf<Boolean?>(null)
    /** The session whose remote sheet is open (pulled up from the capsule); `null` = closed. */
    val remoteSheet = androidx.compose.runtime.mutableStateOf<String?>(null)
    /** "Where to continue?" is open; the card grows out of the badge (`TakeoverStatus`). */
    val takeoverSelection = androidx.compose.runtime.mutableStateOf<TakeoverSelection?>(null)

    /** "Watch together": mirror of the state from the core (`Shared.kt`). */
    val gemeinsam = androidx.compose.runtime.mutableStateOf(SharedStatus())
    /** A group message (`SyncPlayError.text`); the main view or player shows it as a hint and clears it. */
    val sharedError = androidx.compose.runtime.mutableStateOf<String?>(null)

    /**
     * TV: the URL from a tap on a Watch Next entry (`TvActivity`, `TvContinueWatchingShelf`). `TvMain`
     * reads it, opens the title and resets it to `null`. The same "swiftly://titel/<id>" URL tvOS Top
     * Shelf uses (`ShelfProvider.swift`), but without `onOpenURL`: Android delivers it via the intent.
     */
    val deepLink = androidx.compose.runtime.mutableStateOf<android.net.Uri?>(null)

    /** Token of the player's media session; the playback service attaches its notification to it. */
    var mediaToken: android.media.session.MediaSession.Token? = null

    /** Term, results and search state; they survive section changes as on iOS. */
    val search = SearchState()

    /** Is Seerr connected? If not, nothing of it is visible anywhere. */
    val seerrConnected = androidx.compose.runtime.mutableStateOf(false)
    /** The Engine's admin switch "Anfragen" (the core's `ServerFacts`); true for every other server. Off: the whole requests side reads as not connected. */
    val requestsOn = androidx.compose.runtime.mutableStateOf(true)
    /** Counts the answers about requests, so a page that asked [requestsOffered] before one looks again. */
    private val requestsAnswers = androidx.compose.runtime.mutableIntStateOf(0)
    /** Whether the settings show the "Anfragen" switch and the Seerr row ([RustKern.requestsOffered]). */
    fun requestsOffered(): Boolean {
        // Read, so the page draws again when one of them changes.
        listOf(requestsAnswers.intValue, accountSwitch.intValue, seerrConnected.value)
        return requestsOn.value && runCatching { rk.requestsOffered() }.getOrDefault(false)
    }
    /** The profile ([seerrKey]) whose Swiftly Engine answers its requests itself; found at a connect, never stored. */
    private val seerrEngineFor = androidx.compose.runtime.mutableStateOf<String?>(null)
    /** The stored Seerr session was checked and is good (iOS `SeerrModel.carries`): the settings row says "Angemeldet" only then. */
    val seerrCarries = androidx.compose.runtime.mutableStateOf(false)
    /**
     * The profile ([seerrKey]) and the stored session Seerr clearly refused, when signing in again did not help either (iOS
     * `SeerrModel.refused`): the requests side hides until a sign-in works; at a Swiftly Engine that offers requests, the Engine answers
     * meanwhile ([seerrAccess]). In memory only; another session is another matter.
     */
    private var seerrRefused by androidx.compose.runtime.mutableStateOf<Pair<String, String>?>(null)
    /** The profile and the stored session its Seerr took ([seerrAnswer]): it is not asked about every minute any more. */
    private var seerrGood: Pair<String, String>? = null
    /** What Seerr says to the stored session; `null` when none is in use, or when it is another one by now. Whose it is, is noted from the same answer. */
    private suspend fun seerrAnswer(): de.paulherter.swiftly.rustcore.SeerrSessionState? {
        val profile = seerrKey(); val access = seerrStored() ?: return null
        if (access != seerrAccess()) return null
        val connection = SeerrScreens.connectionOf(access) ?: return null
        val mediaUser = seerrMediaUser()
        val found = kotlinx.coroutines.withContext(kotlinx.coroutines.Dispatchers.IO) {
            try { rk.core().seerrModel(connection, null).appliesFor(mediaUser.orEmpty()) }
            catch (e: kotlinx.coroutines.CancellationException) { throw e }
            catch (_: Exception) { null }
        }
        if (seerrKey() != profile || seerrStored() != access) return null
        if (found == null) return de.paulherter.swiftly.rustcore.SeerrSessionState.UNREACHABLE
        if (mediaUser != null) seerrOwnerLearn(found.owner)
        if (found.state == de.paulherter.swiftly.rustcore.SeerrSessionState.VALID) seerrGood = profile to access
        return found.state
    }
    /**
     * A page or a check has opened Seerr, and it ended [signedIn] or not. Only Seerr's own no hides the requests side: with
     * [silent], or when the session itself gets no answer, everything stays visible.
     */
    suspend fun seerrOpened(signedIn: Boolean, silent: Boolean) {
        // The Engine answers in place of a Seerr that refused: what was opened is the Engine, no word about that Seerr's session.
        if (seerrStored() != null && seerrAnsweredByEngine) return seerrState()
        val refused = !signedIn && !silent && seerrAnswer() == de.paulherter.swiftly.rustcore.SeerrSessionState.INVALID
        seerrRefused = if (refused) seerrStored()?.let { seerrKey() to it } else null
        seerrState()
    }
    internal var seerrChecking: kotlinx.coroutines.Job? = null
        private set
    /** At a connect (as `AppModel` does): asks with the stored session; only a refused one is opened again. */
    private suspend fun seerrCheck() {
        if (!requestsOn.value) return
        seerrStart.await()
        when (seerrAnswer()) {
            null -> Unit
            de.paulherter.swiftly.rustcore.SeerrSessionState.INVALID -> seerrLookUp()
            else -> { seerrRefused = null; seerrState() }
        }
    }
    /** Checks the stored session once per start of the profile page (as `SeerrModel.lookUp`): the same open the settings page does, nothing drawn. */
    suspend fun seerrLookUp() {
        // A refused session is asked again too: it may be good by now.
        if (!requestsOn.value || seerrAccess() == null) { seerrCarries.value = false; return }
        val host = SeerrSetupHost(this, kotlinx.coroutines.CoroutineScope(kotlinx.coroutines.Dispatchers.Default))
        host.openLinked(de.paulherter.swiftly.rustcore.seerrModeFromSetting(host.storedMode()), byHand = false)
    }
    /** The shared core's Seerr screens over the stored connection (call from a background thread). */
    val seerr by lazy { SeerrScreens(this) }

    private var homeFlowKey = ""
    private var homeFlowValue: SeerrHomeFlow? = null
    /**
     * The Seerr state of the Start page, kept here and not in the page: a tab switch takes the page out of composition, and a
     * flow made again with it lost its answer and its "settled", so every return held the rows back until Seerr answered (the
     * iPhone keeps it in the bridge). One per server and account; another one starts the profile's first read again.
     */
    fun seerrHomeFlow(): SeerrHomeFlow {
        val key = seerrKey() + "|" + settings.serverKey()
        homeFlowValue?.takeIf { homeFlowKey == key }?.let { return it }
        return SeerrHomeFlow(this).also { homeFlowValue = it; homeFlowKey = key }
    }

    /**
     * One Seerr session per server AND profile (the core names the slot): another profile of the same server never reads
     * this cookie. A session kept under the old per-server key goes to the profile signed in at the first start after the
     * update, and only to it.
     */
    fun seerrKey(): String {
        val server = seerrServer()
        val user = seerrUserName() ?: return seerrSessionSlot(server, "")
        val key = seerrSessionSlot(server, user)
        val old = "seerr|$server"
        if (server.isNotEmpty() && store.vaultRead(key) == null) {
            store.vaultRead(old)?.let { store.vaultWrite(key, it); store.vaultWrite(old, null) }
        }
        return key
    }
    /** The active server as the Seerr entries name it: lower case, no trailing slash (`SeerrModel.serverForm`). */
    fun seerrServer(): String = store.accounts?.let { KernRules.bundleActive(it) }?.let {
        runCatching { org.json.JSONObject(it).optString("serverURL") }.getOrNull()
    }.orEmpty().lowercase().trimEnd('/')
    /** This server's access as stored, for the settings sync. */
    fun seerrStored(): String? = store.vaultRead(seerrKey())

    /**
     * What the requests side asks with. A Swiftly Engine is its own request server and takes the account's own token as the session
     * (`SeerrModel.useEngine`): in memory only, not stored, not synced. A Seerr stored at another address keeps the upper hand as
     * long as it does not refuse its session ([seerrRefused]); one an earlier search found has given way by then
     * ([serverFactsRefresh]).
     */
    fun seerrAccess(): String? {
        val stored = seerrStored()
        if (seerrEngineFor.value != seerrKey()) return stored
        val own = seerrEngineAccess() ?: return stored
        val address = stored?.let { SeerrScreens.connectionOf(it) }?.address?.trim()?.trimEnd('/')?.lowercase()
        return if (stored == null || address == seerrServer() || seerrRefused == (seerrKey() to stored)) own else stored
    }

    /** The account's own access to its Engine; it names no other address than the account's server. */
    private fun seerrEngineAccess(): String? = rk.account()
        ?.takeIf { it.baseUrl.trim().trimEnd('/').lowercase() == seerrServer() && it.token.isNotEmpty() }
        ?.let { SeerrScreens.accessOf(de.paulherter.swiftly.rustcore.SeerrConnection(it.baseUrl.trimEnd('/'), "connect.sid=${it.token}", emptyList())) }

    /** Whether [access] is the Engine's own session: it is never stored. */
    fun seerrIsEngineSession(access: String): Boolean {
        fun cookie(json: String?) = json?.let { SeerrScreens.connectionOf(it) }?.cookie
        return seerrAtEngine() && cookie(access) != null && cookie(access) == cookie(seerrEngineAccess())
    }

    /** The Engine answers the requests itself: there is no connection a person made, so none to end ("Verbindung trennen"). A Seerr of one's own can take over ("Adresse ändern"). */
    val seerrAnsweredByEngine: Boolean get() = seerrAccess()?.let(::seerrIsEngineSession) ?: false

    /** Connected: there is an access Seerr has not refused, and the server's admin has not switched requests off. */
    fun seerrState() {
        val access = seerrAccess()
        seerrConnected.value = requestsOn.value && access != null && seerrRefused != (seerrKey() to access)
    }

    /** Takes over what the core last learned about the active server, without asking it. */
    private fun requestsState() { requestsOn.value = !seerrAtEngine() || runCatching { rk.engineFacts()?.requestsEnabled }.getOrNull() ?: true }

    /**
     * What the active server says about requests (`AppModel.refreshServerFacts`): at every connect and when the server is back. An
     * account stored as Jellyfin before the Engine was told apart is recognised here. No answer keeps what was known.
     */
    suspend fun serverFactsRefresh() {
        requestsAsked = android.os.SystemClock.elapsedRealtime()
        val account = rk.account()
        if (account == null || account.serverKind != de.paulherter.swiftly.rustcore.ServerKind.JELLYFIN) { requestsOn.value = true; return seerrState() }
        val profile = seerrKey(); val server = seerrServer()
        fun same() = seerrKey() == profile && rk.account()?.token == account.token
        if (!seerrStoredAtEngine()) {
            val engine = rk.engineAt(account.baseUrl)
            if (!same()) return
            if (engine != null && engine != seerrMarkedEngine(server)) {
                if (engine) store.rememberQuietly(seerrEngineMark(server), "true") else store.forget(seerrEngineMark(server))
            }
        }
        if (!seerrAtEngine()) { requestsOn.value = true; seerrEngineFor.value = null; return seerrState() }
        val facts = rk.engineFactsAsk() ?: return
        if (!same()) return
        requestsOn.value = facts.requestsEnabled
        requestsAnswers.intValue++
        // Only an Engine that answered names features; with requests on it answers the request screens itself.
        if (facts.requestsEnabled && facts.features.isNotEmpty()) {
            seerrEngineFor.value = profile
            seerrLeaveForEngine()
        }
        seerrState()
    }

    /** When the active server was last asked about requests (`elapsedRealtime`). */
    private var requestsAsked = 0L

    /**
     * The Engine's administrator may switch requests on or off while the app is open: asked again every minute and when the app comes
     * back to the front, not while something plays. Switched on, a Seerr of one's own is checked first, as at a connect; later it is
     * asked as long as it has not said that its session is good: it may not have answered at the start.
     */
    internal suspend fun requestsFollow(gapMs: Long) {
        if (play.value != null || !seerrAtEngine() || android.os.SystemClock.elapsedRealtime() - requestsAsked < gapMs) return
        val before = requestsOn.value
        serverFactsRefresh()
        val own = seerrStored()?.takeIf { !seerrAnsweredByEngine }
        if (!before || own != null && seerrGood != (seerrKey() to own)) seerrCheck()
    }

    /** A Seerr an earlier search found next to the Engine gives way to it; one a person typed stays. */
    private fun seerrLeaveForEngine() {
        if (seerrEngineFor.value == seerrKey() && SeerrHttpsMove(seerrMoveState) { rk.core() }.needed()) seerrDrop()
    }
    /** Called on connect and disconnect here; the sync carries it to the other devices. */
    var seerrChanged: (() -> Unit)? = null

    /**
     * The server's connection of the profile with this [slot] was newer: take it over, as `SeerrModel.adopt`. "" = disconnected.
     * [timed] keeps its change time, before a move to https can mark that time as the app's own doing ([ownDoing]). For the
     * active profile the move is decided before anything may ask Seerr ([SeerrStartGate.adopt]).
     */
    fun seerrAdopt(access: String, slot: String, timed: () -> Unit) {
        val old = store.vaultRead(slot)
        if (old == access || (old == null && access.isEmpty())) return timed()
        if (slot != seerrKey()) { store.vaultWrite(slot, access.ifEmpty { null }); return timed() }
        seerrStart.adopt(run, SeerrHttpsMove(seerrMoveState) { rk.core() }, access) {
            store.vaultWrite(slot, access.ifEmpty { null })
            timed()
            seerrLeaveForEngine()
            seerrState()
        }
    }

    /** The active account's name for the automatic Seerr sign-in; `null` while it is not known. */
    fun seerrUserName(): String? = store.accounts?.let { KernRules.bundleActive(it) }?.let {
        runCatching { org.json.JSONObject(it).optString("userName") }.getOrNull()
    }?.takeIf { it.isNotEmpty() }
    /** The active account is on a Swiftly Engine (its stored kind, or recognised since): the Engine answers requests itself. */
    fun seerrAtEngine(): Boolean = seerrStoredAtEngine() || kind() == "jellyfin" && seerrMarkedEngine(seerrServer())
    private fun seerrMarkedEngine(server: String) = server.isNotEmpty() && store.rememberValue(seerrEngineMark(server)) == "true"
    /** The servers of all accounts that are Swiftly Engines, by their stored kind or recognised since. */
    internal fun seerrEngines(): List<String> = listedAccounts(store.accounts).filter { it.engine || seerrMarkedEngine(it.server) }.map { it.address }.distinct()
    internal fun seerrStoredAtEngine(): Boolean = store.accounts?.let { KernRules.bundleActive(it) }?.let {
        runCatching { org.json.JSONObject(it).optString("kind") }.getOrNull()
    } == "swiftly"
    /** The stored password of the active account (Keystore vault); `null` while the server or user is not known. */
    fun seerrPasswordSource(): VaultSeerrPassword? {
        val server = seerrServer(); val user = seerrUserName() ?: return null
        return if (server.isEmpty()) null else VaultSeerrPassword(store, server, user)
    }
    private val ownAccountSlot get() = seerrOwnAccountSlot(seerrServer(), seerrUserName().orEmpty())
    /** The profile uses another Seerr account than the media server account's own ([seerrOwnAccountSlot]). Setting `false` notes it, too. */
    var seerrOwnAccount: Boolean
        get() = store.rememberValue(ownAccountSlot) == "true"
        set(own) = store.rememberQuietly(ownAccountSlot, own.toString())
    /**
     * Whether nothing may sign in to Seerr by itself: the profile uses another Seerr account, or a session is stored of which nobody
     * noted whose it is (one from an earlier version). The last answer Seerr gave it may say so, and that is kept then. `false` without a
     * session: a new device signs in as ever. Off the main thread; it reads the core's cache.
     */
    fun seerrAsksFirst(): Boolean {
        store.rememberValue(ownAccountSlot)?.let { return it == "true" }
        val mediaUser = seerrMediaUser() ?: return false
        val session = seerrStored()?.let { SeerrScreens.connectionOf(it) }?.takeIf { it.cookie.isNotEmpty() } ?: return false
        val owner = rk.core().seerrSessionOwner(session, mediaUser)
        seerrOwnerLearn(owner)
        return owner != de.paulherter.swiftly.rustcore.SessionOwner.MEDIA_ACCOUNT
    }
    /** The user id Seerr would know the active account by; `null` where it knows nobody by one: only Jellyfin, and no Swiftly Engine. */
    private fun seerrMediaUser(): String? = store.accounts?.let { KernRules.bundleActive(it) }?.takeIf { !seerrAtEngine() }?.let { seerrMediaUser(it, seerrServer()) }
    /** The same for any profile, by its stored [session] on [server]. */
    internal fun seerrMediaUser(session: String, server: String): String? = runCatching { org.json.JSONObject(session) }.getOrNull()
        ?.takeIf { it.optString("kind", "jellyfin") == "jellyfin" && !seerrMarkedEngine(server) }?.optString("userID")?.takeIf { it.isNotEmpty() }
    /** Seerr said whose account the stored session is. Kept once: what a sign-in noted stands. */
    private fun seerrOwnerLearn(owner: de.paulherter.swiftly.rustcore.SessionOwner) {
        if (owner == de.paulherter.swiftly.rustcore.SessionOwner.UNKNOWN || store.rememberValue(ownAccountSlot) != null) return
        seerrOwnAccount = owner == de.paulherter.swiftly.rustcore.SessionOwner.ANOTHER
    }
    /** The app is about to store [access] by itself: with another cookie than the stored one the media server account signed in; what is noted already stands. */
    private fun seerrSignedInByItself(access: String) {
        fun cookie(json: String?) = json?.let { SeerrScreens.connectionOf(it) }?.cookie
        if (cookie(access) != cookie(seerrStored())) seerrOwnerLearn(de.paulherter.swiftly.rustcore.SessionOwner.MEDIA_ACCOUNT)
    }
    /** The Seerr form signed in with the Jellyfin account: keep the password for the silent sign-in. */
    fun seerrPasswordRemember(user: String, password: String) {
        if (password.isNotEmpty() && user.isNotEmpty()) {
            VaultSeerrPassword(store, seerrServer(), user).remember(password)
            seerrMoveRetry(user)
        }
    }

    /** The password was saved again, or the Seerr page opened: the next start tries the move to https again (off the main thread). */
    fun seerrMoveRetry(user: String) = rk.core().seerrMoveRetry(seerrServer(), user)

    /** The first Seerr requests of a start wait here while the move to https is open ([SeerrScreens.ready]). */
    val seerrStart = SeerrStartGate()

    /** At the start: the stored Seerr session, and its move to https when it needs one (the gate closes before anything reads). */
    fun seerrStartLoad(scope: kotlinx.coroutines.CoroutineScope) {
        val move = SeerrHttpsMove(seerrMoveState) { rk.core() }
        if (move.needed()) seerrStart.begin(scope) { move.run() }
        seerrLoad()
        scope.launch(kotlinx.coroutines.Dispatchers.IO) {
            store.clearStraySeerr(rk.core())
            store.keepSeerr(rk.core())
        }
    }

    /**
     * At the start with nobody signed in, when [seerrStartLoad] does not run: what Seerr answered to people an earlier version signed
     * out goes. An account list that cannot be read is not an empty one; everything stays then ([keepSeerrAnswers]).
     */
    internal fun seerrAnswersOfNobody() {
        run.launch(kotlinx.coroutines.Dispatchers.IO) { runCatching { if (accountId().isEmpty()) store.keepSeerr(rk.core()) } }
    }

    internal val seerrMoveState: SeerrMoveState = object : SeerrMoveState {
        private val configKey get() = "seerrServer|$server"
        override val server get() = seerrServer()
        override val session get() = seerrStored()
        override val config get() = store.rememberValue(configKey)
        override val mode get() = de.paulherter.swiftly.rustcore.seerrModeFromSetting(store.rememberValue("seerrModus|" + settings.serverKey()))
        override val user get() = seerrUserName()
        override val password get() = seerrPasswordSource()
        override val plexToken get() = plexAccountToken()
        override val engine get() = seerrAtEngine()
        override val ownAccount get() = seerrAsksFirst()
        override fun take(session: String, config: String) {
            store.remember(configKey, config)
            seerrSignedInByItself(session)
            store.vaultWrite(seerrKey(), session); seerrState()
            seerrOwnDoing()
        }
        override fun drop() = seerrDrop()
    }

    fun seerrLoad() {
        requestsState()
        seerrState()
    }
    /**
     * Keeps a new session. [byApp]: nobody signed in by hand. While the server's Seerr settings are awaited (before the first answer, or
     * after a sign-out took them off this device), such a session is noted as the app's own doing, and the settings sync lets the server's connection win. A
     * sign-in again to a Seerr a person connected stays the person's.
     */
    fun seerrRemember(access: String, byApp: Boolean = false) {
        fun address(json: String?) = json?.let { SeerrScreens.connectionOf(it) }?.address?.trim()?.trimEnd('/')?.lowercase()
        val time = store.rememberValue(seerrSessionTimeSlot(seerrServer(), seerrUserName().orEmpty()))?.toDoubleOrNull() ?: 0.0
        val byPerson = !byApp || (time > 0 && address(seerrStored()) == address(access))
        if (byApp) seerrSignedInByItself(access)
        store.vaultWrite(seerrKey(), access); seerrState(); seerrChanged?.invoke()
        if (!byPerson && settingsSync.awaitsSeerrSettings()) seerrOwnDoing()
    }
    /**
     * Whether a person disconnected Seerr, here or on another device, and nobody has signed in since: then the password signs nobody in
     * by itself. A session the app gave up leaves a time below zero instead ([ownDoing]).
     */
    fun seerrDisconnected(): Boolean = seerrStored() == null &&
        (store.rememberValue(seerrSessionTimeSlot(seerrServer(), seerrUserName().orEmpty()))?.toDoubleOrNull() ?: 0.0) > 0

    /** The plex.tv token of a Plex media server account (the "Mit Plex" way), else null. */
    fun plexAccountToken(): String? = store.accounts?.let { KernRules.bundleActive(it) }?.let {
        runCatching { org.json.JSONObject(it).optJSONObject("plex")?.optString("accountToken") }.getOrNull()
    }?.takeIf { it.isNotEmpty() }
    fun seerrDisconnect() {
        // A Swiftly Engine answers again from now on ([seerrAccess]).
        store.forget(ownAccountSlot)
        store.vaultWrite(seerrKey(), null); seerrState(); seerrChanged?.invoke()
    }
    /**
     * The app gives the session up by itself; nobody signed out. The sync must not report it ([ownDoing]): a disconnect deletes the
     * password on Apple devices. When nobody knows whose account it was, that is noted: this device would look like a new one from now on
     * and sign in by itself.
     */
    fun seerrDrop() {
        if (seerrAsksFirst()) seerrOwnAccount = true
        store.vaultWrite(seerrKey(), null); seerrState()
        seerrOwnDoing()
    }
    private fun seerrOwnDoing() {
        val time = seerrSessionTimeSlot(seerrServer(), seerrUserName().orEmpty())
        ownDoing(store.rememberValue(time))?.let { store.remember(time, it) }
    }
    fun seerrAddress(): String? = seerrAccess()?.let {
        runCatching { org.json.JSONObject(it).optString("adresse") }.getOrNull()
    }

    /**
     * Is the app running on a TV? Then TV UI and no downloads, as on tvOS.
     * Three signals, any one suffices: Leanback, the system's television mode, and Amazon's Fire TV
     * feature. Not every Fire OS reports Leanback reliably.
     */
    val isTv: Boolean by lazy {
        packageManager.hasSystemFeature(android.content.pm.PackageManager.FEATURE_LEANBACK) ||
            packageManager.hasSystemFeature("amazon.hardware.fire_tv") ||
            getSystemService(android.app.UiModeManager::class.java)?.currentModeType ==
                android.content.res.Configuration.UI_MODE_TYPE_TELEVISION
    }

    /** Keeps the synced settings equal across devices (`SettingsSyncRun`). */
    val settingsSync by lazy { SettingsSyncRun(this, run) }

    /** Downloads; the list lives as long as the app, like `DownloadManager` on iOS. */
    val downloads by lazy { DownloadManager(this) }

    /** The `userID` of the current account; downloads and pending reports hang off it. */
    fun accountId(): String = store.accounts?.let { KernRules.bundleActive(it) }?.let {
        runCatching { org.json.JSONObject(it).optString("userID") }.getOrNull()
    }.orEmpty()

    /** Report the end of playback; if that fails, the position is stored and reported later. */
    fun playbackEnd(position: Double) {
        run.launch {
            val message = runCatching {
                kotlinx.coroutines.withContext(kotlinx.coroutines.Dispatchers.IO) { rk.playbackEnd(position).await() }
            }.getOrDefault("")
            toStop(message)
            support.watchSave(force = true)
            logWrite()
            // Remembered titles, series and episodes carry the state from before watching: opening a series
            // afterwards would otherwise show yesterday's ticks and bars (`SeriesCache.forget` in
            // `reportStopped`).
            titleCache.clear(); seriesCache.clear(); episodesCache.clear()
            playbackEnded.intValue += 1
        }
    }

    /** Store a pending report from the core, on close and on episode change. */
    fun pendingReportStore(message: String) {
        store.remember(PendingReports, KernRules.pendingReportRecord(store.rememberValue(PendingReports) ?: "[]", message))
    }

    /**
     * **After every stop:** close, episode change, quality change. `meldung` is the pending report
     * from the core, empty if the stop arrived. Then what the core makes of it (mirrors
     * `AppModel.reportStopped`): the download's watch state, with and without network, and an
     * arrived report clears the pending one for the same title.
     */
    fun toStop(message: String?) {
        if (!message.isNullOrEmpty()) pendingReportStore(message)
        val o = runCatching {
            org.json.JSONObject(rk.stoppsProcess(store.rememberValue(PendingReports) ?: "[]", downloads.listJson(), settings.loadNextEpisode))
        }.getOrNull() ?: return
        store.remember(PendingReports, o.getString("ablage"))
        val a = o.getJSONArray("posten")
        downloads.watchStateAdopt((0 until a.length()).map { DownloadItem.read(a.getJSONObject(it)) })
    }

    /** The core's log lines (start, stopped, switch) go to logcat under "Swiftly". Never on the main thread: the core may be busy. */
    fun logWrite() {
        run.launch(kotlinx.coroutines.Dispatchers.IO) {
            rk.logFetch().takeIf { it.isNotEmpty() }?.lines()?.forEach { AppLog.writeOut("[Melden] $it") }
        }
    }

    /**
     * **After a successful connection**, the only point where the server is demonstrably reachable:
     * send what was left over, then catch up watched state and "still on the server" for downloads.
     */
    suspend fun postConnect() {
        if (serverName.value == null) return
        // **Report first, then read**, or the server list returns the state from before the flight.
        val raw = store.rememberValue(PendingReports) ?: "[]"
        if (raw != "[]") runCatching { rk.pendingSubmit(raw).await() }.getOrNull()?.let { completed ->
            // From the store as it is now; a new one may have arrived while waiting.
            store.remember(PendingReports, KernRules.pendingDone(store.rememberValue(PendingReports) ?: "[]", completed))
        }
        logWrite()
        downloads.follow()
        settingsSync.rebind()
        settingsSync.request(null)
        serverFactsRefresh()
        // Beside the connect: a Seerr that does not answer must not hold up what comes after it.
        seerrChecking?.cancel()
        seerrChecking = run.launch { seerrCheck() }
    }

    /**
     * Fetch posts from the core, then the loading sheet; what is already there drops out first.
     * `abwarten`: if the call comes from a sheet that is sliding down, the loading sheet waits for it.
     * **One sheet at a time**; two at once would be two cards crossing.
     */
    /**
     * **Ask for notifications only at the first download**, the usual moment: then the user knows
     * why. Not asked at startup. `MainActivity` registers the call here (only it can ask) and removes
     * it on exit. **Once:** if the user declines, downloads still run, just without notification, and
     * the app does not ask again.
     */
    @Volatile var messageRightAsk: (() -> Unit)? = null

    private fun messageRightInTimesAsk() {
        if (Build.VERSION.SDK_INT < 33) return
        if (androidx.core.content.ContextCompat.checkSelfPermission(this, android.Manifest.permission.POST_NOTIFICATIONS)
            == android.content.pm.PackageManager.PERMISSION_GRANTED) return
        if (store.rememberValue(MESSAGE_RIGHT_ASKED) == "1") return
        val ask = messageRightAsk ?: return
        store.remember(MESSAGE_RIGHT_ASKED, "1")
        ask()
    }

    fun downloadsCreate(ids: List<String>, title: String, waitFor: Long = 0, quality: String = "original", audio: String = "all") {
        messageRightInTimesAsk()
        val beginning = android.os.SystemClock.uptimeMillis()
        val asked = accountSwitch.intValue
        run.launch {
            val raw = runCatching { rk.downloadItem(ids.toTypedArray()).await() }.getOrNull() ?: return@launch
            val a = org.json.JSONArray(raw)
            val newOne = mutableListOf<DownloadItem>()
            val images = mutableMapOf<String, String>()
            for (i in 0 until a.length()) {
                val o = a.getJSONObject(i)
                // The quality comes with the load selection: Matroska and estimated size.
                val raw1 = o.getJSONObject("posten")
                val p = if (quality == "original") DownloadItem.read(raw1)
                        else DownloadItem.read(org.json.JSONArray(KernRules.downloadInQuality("[$raw1]", quality)).getJSONObject(0))
                if (downloads.entries(p.id) != null) continue
                // The audio choice from the selection: the server builds the file with that one track.
                newOne += if (audio == "all") p
                          else DownloadItem.read(org.json.JSONArray(rk.downloadWithAudio("[${p.json()}]", audio)).getJSONObject(0))
                o.fieldText("bild")?.let { images[p.id] = it }
                p.seriesIdentifier?.let { sid -> o.fieldText("serienbild")?.let { images[sid] = it } }
            }
            // **The large series header image** goes along, once per series, for the series page in
            // Downloads. At screen width, at least as wide as a 16:9 image needs for the 300 high header
            // area (mirrors `SeriesView.loadImages`).
            for (sid in newOne.mapNotNull { it.seriesIdentifier }.distinct()) {
                if (downloads.headerImage(sid) != null) continue
                val address = runCatching { rk.downloadHeaderImage(sid, headerImageWidth()).await() }.getOrNull()
                if (!address.isNullOrEmpty()) images[downloads.headerId(sid)] = address
            }
            val rest = waitFor - (android.os.SystemClock.uptimeMillis() - beginning)
            if (rest > 0) kotlinx.coroutines.delay(rest)
            // Somebody else is in front by now: the answer belongs to the person who asked.
            if (accountSwitch.intValue != asked) return@launch
            // A single film gets its choice in the loading sheet; a series brings it from the selection.
            if (newOne.isNotEmpty()) loadSheetShow(this@SwiftlyApplication, newOne, images, title,
                                                   qualitySelect = quality == "original" && newOne.size == 1 && newOne[0].art == "film")
        }
    }

    /** Header image width in pixels: page width, at least `heroHeightValue` × 16 / 9. */
    fun headerImageWidth(): Long {
        val m = resources.displayMetrics
        return maxOf(m.widthPixels.toFloat(), 300f * 16f / 9f * m.density).toLong()
    }

    /** Kind, sort order and the loaded titles of the watchlist. */
    val watchlist by lazy { WatchlistState() }

    /**
     * **The server name, once for all pages**, like `AppModel.serverName`. `null` means "not asked
     * yet", empty means "the server reports none".
     * It used to be held per library and arrived after the placeholders, so the header grew by a
     * line and the whole grid shifted down.
     */
    val serverName = androidx.compose.runtime.mutableStateOf<String?>(null)

    suspend fun serverNameLoad() {
        if (serverName.value != null) return
        try {
            serverName.value = kotlinx.coroutines.withContext(kotlinx.coroutines.Dispatchers.IO) {
                rk.serverName().await()
            }
        } catch (e: kotlinx.coroutines.CancellationException) { throw e } catch (_: Exception) {}
    }

    /**
     * Images fade in on first load, as long as `Picture` does on iOS (`motion.select`). What is already in memory
     * appears immediately: Coil does not fade memory hits. [FadingPicture] adds the ease-out curve, which Coil's own fade lacks.
     */
    override fun newImageLoader(context: coil3.PlatformContext): coil3.ImageLoader =
        coil3.ImageLoader.Builder(context).crossfade((de.paulherter.swiftly.design.SwiftlyTokens.Motion.select.response * 1000).toInt())
            .apply {
                // Devices with little memory (1 GB Android TV boxes): a smaller picture memory, so
                // a series page with many episode stills cannot run the app out of memory.
                val lowRam = (context.getSystemService(android.content.Context.ACTIVITY_SERVICE) as? android.app.ActivityManager)?.isLowRamDevice == true
                if (lowRam) {
                    memoryCache { coil3.memory.MemoryCache.Builder().maxSizePercent(context, 0.1).build() }
                }
            }
            // Custom server headers on every image request; without entries the request is unchanged.
            .components {
                add(PictureName)
                add(PictureRetry)
                add(coil3.network.okhttp.OkHttpNetworkFetcherFactory(callFactory = {
                    okhttp3.OkHttpClient.Builder().addInterceptor(PictureWithoutCookie).addInterceptor(HeldPictureCatch()).addInterceptor(OwnHeadersCatch).withOwnRedirects().build()
                }))
            }
            .build()

    // MARK: Custom headers (mirrors `LoginModel.swift`)

    /** The current account's base URL, or `null` when signed out. */
    fun activeServer(): String? = store.accounts?.let { KernRules.bundleActive(it) }?.let {
        runCatching { org.json.JSONObject(it).optString("serverURL") }.getOrNull()
    }?.takeIf { it.isNotEmpty() }

    /** What is entered for a server, for "Advanced". JSON `[{"name","wert"}]`. */
    fun ownHeaders(server: String?): String = server?.let { legacyOwnHeadersRegistered(it) } ?: "[]"

    /**
     * The whole table goes into the vault, **not into settings**: the values are credentials like
     * the device identifier itself. After every successful connection with headers and after "Save".
     */
    fun storeOwnHeaders() {
        val panel = legacyOwnHeadersStore()
        store.vaultWrite(OwnHeaders, if (panel == "{}") null else panel)
    }

    /** Set and store. An empty list removes the server. Only the names go to the log. */
    fun ownHeadersSafe(headers: String, server: String) {
        // The core's table answers; the Swift one is kept in step while Swift `Kern` still makes requests (Plex).
        legacyOwnHeadersSet(server, headers)
        storeOwnHeaders()
        AppLog.writeOut("Eigene Header gesichert: " + legacyOwnHeadersNames(server))
    }

    override fun onCreate() {
        super.onCreate()
        // Debug builds only, before the core exists: hosts the core treats as public although they are local (a `test-hooks` core
        // reads SWIFTLY_TEST_PUBLIC_HOSTS once, when it is created). Written by the test script: `adb shell "echo 192.168.1.5 > /data/local/tmp/swiftly-public-hosts"`.
        if (BuildConfig.DEBUG) runCatching {
            java.io.File("/data/local/tmp/swiftly-public-hosts").takeIf { it.canRead() }?.readText()?.trim()?.takeIf { it.isNotEmpty() }
                ?.let { android.system.Os.setenv("SWIFTLY_TEST_PUBLIC_HOSTS", it, true) }
        }
        // The first frame stands still: the blur veils wait for the first content frame (`StartPage` releases them).
        if (!isTv) de.paulherter.swiftly.design.parts.SwiftlyVeilGate.hold()
        SwiftlyJank.install(this)
        SystemCaptions.start(this)
        deviceSoundFailures.keep(getSharedPreferences("sound-decoders", MODE_PRIVATE), "${BuildConfig.VERSION_CODE}/${android.os.Build.FINGERPRINT}")
        store = Store(this)
        settings = Settings(store)
        settings.serverKey = { activeServer().orEmpty().lowercase().trimEnd('/') }
        // Before anything reads or moves a profile's settings, also with the sync switched off.
        settingsSync.scopeProfileSlots()
        settingsSync.attach()
        var started = 0
        var seenBefore = false
        registerActivityLifecycleCallbacks(object : android.app.Application.ActivityLifecycleCallbacks {
            override fun onActivityStarted(activity: android.app.Activity) {
                if (::looks.isInitialized) looks.iconMoment.onStarted()
                if (started++ != 0) return
                // A sleeping app hears of a change of network late, maybe after its first request. The launch is no return.
                if (seenBefore && ::rk.isInitialized) NetworkMoves.report()
                seenBefore = true
                settingsSync.toFront()
                de.paulherter.swiftly.share.Share.toFront(this@SwiftlyApplication)
            }
            override fun onActivityStopped(activity: android.app.Activity) {
                started--
                if (!::looks.isInitialized) return
                looks.iconMoment.onStopped(activity.isChangingConfigurations,
                    getSystemService(android.os.PowerManager::class.java)?.isInteractive != false)
                looks.leftScreen()
            }
            override fun onActivityCreated(activity: android.app.Activity, savedInstanceState: android.os.Bundle?) {}
            override fun onActivityResumed(activity: android.app.Activity) {}
            override fun onActivityPaused(activity: android.app.Activity) {}
            override fun onActivitySaveInstanceState(activity: android.app.Activity, outState: android.os.Bundle) {}
            override fun onActivityDestroyed(activity: android.app.Activity) {}
        })
        Texts.load(this)
        // The core's own texts (Seerr errors, sign-in, library names) speak the app's language, not its German keys (A21).
        de.paulherter.swiftly.rustcore.setAppLanguage(Texts.language)
        CrashReport.install(this)
        // Beta redirect build: nothing else starts (no core, no billing, no network).
        if (BuildConfig.BETA_REDIRECT) return
        // **Before the session.** Behind a gateway even the first request needs the custom headers.
        store.vaultRead(OwnHeaders).orEmpty().let { legacyOwnHeadersLoad(it) }
        headersOfNobody()
        tvShelfStart()
        run.launch(kotlinx.coroutines.Dispatchers.IO) { StartPreview.clean(this@SwiftlyApplication) }
        val language = Texts.language
        rk = RustKern(this)
        NetworkMoves.listen(this)
        rk.librariesOff = { settings.librariesOff }
        // The core-owned switches come from the store before the first list loads, not only once the settings page was opened.
        settings.coreSwitchesChanged = { KernRules.storedSettingsApply(this) }
        KernRules.storedSettingsApply(this)
        qualityReport()
        sessionEventsListen()
        sharedListen(run)
        playOrdersListen(run)
        support = de.paulherter.swiftly.support.Support(this)
        support.start()
        looks = de.paulherter.swiftly.support.Looks(this)
        looks.start()
        seerrAnswersOfNobody()
        // Watched time goes to storage at most once a minute (`WatchTimeCounter.needsSave`), and in
        // full at the end of playback (`playbackEnd`).
        run.launch { while (true) { kotlinx.coroutines.delay(60_000); support.watchSave(force = false) } }
    }

    /** Mobile data only when the active network is cellular and neither Wi-Fi nor Ethernet. */
    private fun networkKind(): de.paulherter.swiftly.rustcore.RuleNetworkKind {
        val cm = getSystemService(android.net.ConnectivityManager::class.java)
        val c = runCatching { cm?.getNetworkCapabilities(cm.activeNetwork) }.getOrNull()
        val mobile = c != null && c.hasTransport(android.net.NetworkCapabilities.TRANSPORT_CELLULAR) &&
            !c.hasTransport(android.net.NetworkCapabilities.TRANSPORT_WIFI) &&
            !c.hasTransport(android.net.NetworkCapabilities.TRANSPORT_ETHERNET)
        return if (mobile) de.paulherter.swiftly.rustcore.RuleNetworkKind.MOBILE else de.paulherter.swiftly.rustcore.RuleNetworkKind.WIFI
    }

    /** Direct Play, bitrate and the subtitle look's file switch to the facade, at startup, on every change and before each start. */
    fun qualityReport() {
        // The core picks the limit of the current network; the facade takes Mbit/s, 0 = unlimited.
        val bits = de.paulherter.swiftly.rustcore.maxBitrate(
            networkKind(), settings.alwaysDirectPlay, settings.bitratesLimit.toLong(), settings.bitratesLimitMobile.toLong(),
        )
        rk.playbackSelection(settings.alwaysDirectPlay, if (bits >= 1_000_000_000L) 0L else bits / 1_000_000L)
        rk.subtitleLookReport(settings.subtitleLook)
    }


    /**
     * Restores the current account. **Migration:** a single old-format session becomes a bundle at
     * the first start, so nobody has to sign in again.
     */
    /** The phase the app starts in, from the core's start state (u7-5 round 2). Blocking: reads the secret store. */
    fun startPhase(): StartPhase {
        val signedIn = sessionAgainFromSet()
        val needs = !signedIn && runCatching { rk.startNeedsSignIn() }.onFailure { AppLog.writeOut("[Anmeldung] startNeedsSignIn failed: $it") }.getOrDefault(false)
        AppLog.writeOut("[Anmeldung] start: signedIn=$signedIn needsSignIn=$needs")
        return startPhaseFor(signedIn, needs)
    }

    fun signedOutAgain(again: Boolean) { AppLog.writeOut("[Anmeldung] after sign-out: core says needs sign-in = $again") }

    fun sessionAgainFromSet(): Boolean {
        if (store.accounts == null) {
            store.session?.let { alt -> KernRules.bundleFromSession(alt).takeIf { it.isNotEmpty() }?.let { store.accounts = it } }
        }
        val bundle = store.accounts ?: return false
        val active = KernRules.bundleActive(bundle).takeIf { it.isNotEmpty() } ?: return false
        return try { rk.sessionSet(active); true } catch (e: Exception) { false }
    }

    /**
     * A sentence for server selection after a revoked login was signed out. The page shows it as an
     * error and clears it.
     */
    val loginHint = androidx.compose.runtime.mutableStateOf<String?>(null)
    private var sessionChecked = false

    /**
     * Mirrors `AppModel` after restore. **If the device is no longer valid** (removed in the
     * dashboard, password changed), sign out: if an account remains, the next one becomes current,
     * otherwise go to server selection. Otherwise the app opened on an empty home page with an
     * error, reachable only via Profile → Sign out. Runs in `run`, not in the main view, which
     * tears down on sign-out and would cancel the check midway.
     */
    fun sessionCheck() {
        // Once per start, as on Apple; not on every rotation that rebuilds the main view.
        if (sessionChecked) return
        sessionChecked = true
        accountPreGiftFetch()
        // The account this check asks about: the answer may come after the user switched to another one.
        val checked = store.accounts?.let { KernRules.bundleActiveId(it) }.orEmpty()
        run.launch {
            val applies = runCatching {
                kotlinx.coroutines.withContext(kotlinx.coroutines.Dispatchers.IO) { rk.sessionApplies().await() }
            }.getOrDefault(true)
            if (applies) return@launch
            revokedSignOff(checked)
        }
    }


    /** A page saw the server refuse the sign-in (a 401): ask the token once, then the same revoked sign-off as the start check (u7-5). */
    fun revokedFromPage() {
        val checked = store.accounts?.let { KernRules.bundleActiveId(it) }.orEmpty()
        if (!revokedCheckDueFor(revokedFromPageFor, checked)) return
        revokedFromPageFor = checked
        run.launch {
            val applies = runCatching {
                kotlinx.coroutines.withContext(kotlinx.coroutines.Dispatchers.IO) { rk.sessionApplies().await() }
            }.getOrDefault(true)
            AppLog.writeOut("[Anmeldung] Seite sah 401, Token gilt noch: $applies")
            if (applies) { revokedFromPageFor = null; return@launch }
            revokedSignOff(checked)
        }
    }
    private var revokedFromPageFor: String? = null

    /**
     * "Neu anmelden" on the error page of a refused token (r12-r8): signs the account out and leaves for the u7-5 route (`markRevoked`, then the
     * accounts page of "needs sign-in") without asking the server again: it may still accept the token while plex.tv refuses it.
     */
    fun signInAgainFromPage() {
        val checked = store.accounts?.let { KernRules.bundleActiveId(it) }.orEmpty()
        run.launch { AppLog.writeOut("[Anmeldung] Neu anmelden von der Fehlerseite"); revokedSignOff(checked) }
    }

    /** The token no longer opens the server: sign this account out and say why (as after a failed check). */
    private suspend fun revokedSignOff(checkedKey: String) {
        val kindBefore = rk.kind()
        // Only the checked account goes, and only while it is the one in use (core rule `sign_out_revoked`).
        val rest = store.accounts?.let { KernRules.bundleSignOutRevoked(it, checkedKey) } ?: return
        val name = username()
        val address = activeServer().orEmpty()
        val proceed = rest.takeIf { it.isNotEmpty() }?.let { KernRules.bundleActive(it) }
            ?.let { runCatching { org.json.JSONObject(it).optString("userName") }.getOrNull() }
        val sentence = if (proceed.isNullOrEmpty()) de.paulherter.swiftly.shared.translated("Die Anmeldung gilt nicht mehr.")
                   else de.paulherter.swiftly.shared.translated("Die Anmeldung von %@ gilt nicht mehr. Jetzt angemeldet als %@.", name, proceed)
        AppLog.writeOut("Anmeldung widerrufen, abgemeldet (weiteres Konto: ${!proceed.isNullOrEmpty()})")
        // The core remembers this server as "needs sign-in", also while another account takes over: it keeps its own row (F-52). With nobody
        // left, the next start (and this one) opens the accounts page.
        runCatching { kotlinx.coroutines.withContext(kotlinx.coroutines.Dispatchers.IO) { rk.markRevoked(kindBefore, address, name) } }
            .onFailure { AppLog.writeOut("[Anmeldung] markRevoked($kindBefore) failed: $it") }
            .onSuccess { AppLog.writeOut("[Anmeldung] markRevoked($kindBefore) done") }
        if (proceed.isNullOrEmpty()) loginHint.value = sentence
        if (!signOutNow(checkedKey, refused = true)) {
            // Still signed in: no row for it, and nobody took over.
            loginHint.value = null
            runCatching { kotlinx.coroutines.withContext(kotlinx.coroutines.Dispatchers.IO) { rk.forgetSignIn(kindBefore, listOf(address)) } }
            return
        }
        if (!proceed.isNullOrEmpty()) sayShort(sentence)
    }

    /**
     * **What happens to a Plex server during the session**: it moves between addresses with the
     * network, and its token can run out. The core collects both; here they are taken over. A moved
     * server is stored again (the bundle keeps the newest address), a revoked token signs out like
     * a rejected device does. Only while a Plex account is current.
     */
    private fun sessionEventsListen() {
        run.launch {
            while (true) {
                kotlinx.coroutines.delay(4000)
                if (rk.kind() != "plex") continue
                val checked = store.accounts?.let { KernRules.bundleActiveId(it) }.orEmpty()
                val events = runCatching {
                    org.json.JSONObject(kotlinx.coroutines.withContext(kotlinx.coroutines.Dispatchers.IO) { rk.sessionEvents().await() })
                }.getOrNull() ?: continue
                val moved = events.optString("moved")
                if (moved.isNotEmpty()) store.accounts?.let { bundle ->
                    // A late event of an account that was left meanwhile only updates its address;
                    // recording makes the account current, so the one that is current stays so.
                    val current = KernRules.bundleActiveId(bundle)
                    var next = KernRules.bundleRecord(moved, bundle)
                    // What is stored per server follows the account to its new address.
                    val account = KernRules.bundleActiveId(next)
                    // A session from before profiles were told apart gets its profile's name first.
                    if (account == current) seerrKey()
                    val clear = movedAccount(bundle, account, moved)?.let {
                        moveServerKeys(it, store.plain, SharedStringPrefs(getSharedPreferences("swiftly-core", MODE_PRIVATE)), store::vaultRead, store::vaultWrite)
                    }
                    if (current.isNotEmpty() && KernRules.bundleActiveId(next) != current) next = KernRules.bundleSwitch(next, current)
                    store.accounts = next
                    // Only now: until the accounts name the new address, the old entries are the ones in use.
                    clear?.invoke()
                    if (account == current) { settingsSync.scopeProfileSlots(); settings.librariesNewRead(); settingsSync.rebind() }
                }
                if (events.optBoolean("revoked")) revokedSignOff(checked)
            }
        }
    }

    /** Whether the current server can do this (`ServerCapability`, e.g. "quickConnect"); the screens show only what it can. */
    fun can(capability: String): Boolean = if (::rk.isInitialized) rk.can(capability) else true

    /** The current account's kind: "jellyfin", "emby" or "plex". */
    fun kind(): String = if (::rk.isInitialized) rk.kind() else "jellyfin"

    /**
     * What the current account dictates: `EnableNextEpisodeAutoPlay` and the download right
     * `EnableContentDownloading`. Anyone who never toggled "Next episode automatically" follows the
     * server, like `AppModel` on iOS; without the right the download buttons disappear. **One
     * request for both**, in the background and without error message: if nothing comes back, the
     * own choice stays and the right stays "unknown", i.e. allowed.
     */
    fun accountPreGiftFetch() {
        settings.nextAutomaticAccount = ""
        settings.downloadRightAccount = ""
        settings.convertAllowedAccount = ""
        settings.downloadQualityAccount = ""
        run.launch {
            val parts = runCatching {
                kotlinx.coroutines.withContext(kotlinx.coroutines.Dispatchers.IO) { rk.accountDefaults().await() }
            }.getOrDefault("||").split("|")
            settings.nextAutomaticAccount = parts.getOrElse(0) { "" }
            settings.downloadRightAccount = parts.getOrElse(1) { "" }
            settings.convertAllowedAccount = parts.getOrElse(2) { "" }
            settings.downloadQualityAccount = parts.getOrElse(3) { "" }
        }
    }

    /** The current account's name, for the profile badge. */
    fun username(): String = store.accounts?.let { KernRules.bundleActive(it) }?.let {
        runCatching { org.json.JSONObject(it).optString("userName") }.getOrNull()
    }.orEmpty().ifEmpty { "?" }

    /**
     * **Who did not answer**, mirrors `AppModel.serverAddress`. The host name of the active
     * account's server (not the last typed address), else "The server".
     * This is the real gain in the failure state: it shows at a glance whether the server is down
     * or you are on the wrong network.
     */
    fun serverAddress(): String =
        activeServer()?.let { runCatching { java.net.URI(it).host }.getOrNull() }
            ?.takeIf { it.isNotEmpty() } ?: de.paulherter.swiftly.shared.translated("Der Server")

    /** The whole address of the server a page names [shown]; `null` when that is another one than the account's (Seerr). */
    fun addressOf(shown: String?): String? = activeServer()?.takeIf { shown == serverAddress() }

    /** The core's answer to where a sign-in is recorded; replaced by the unit test. */
    internal var settled: (session: String, refused: String?, bundle: String) -> String = { s, r, b -> rk.sessionSettled(s, r, b) }

    /** The password of the last sign-in until its account is recorded ([sessionRecord]); then it is in the vault only. */
    @Volatile internal var typedPassword: TypedPassword? = null

    /** The password typed for [session] goes to the vault under the address the account is recorded at, where the Seerr sign-in looks for it. */
    private suspend fun passwordKeep(session: String, kept: String) {
        val typed = typedPassword?.takeIf { it.session == session } ?: return
        typedPassword = null
        kotlinx.coroutines.withContext(kotlinx.coroutines.NonCancellable + kotlinx.coroutines.Dispatchers.IO) {
            runCatching {
                val server = org.json.JSONObject(kept).optString("serverURL")
                if (server.isEmpty()) return@runCatching
                VaultSeerrPassword(store, server, typed.user).remember(typed.password)
                rk.core().seerrMoveRetry(server.lowercase().trimEnd('/'), typed.user)
            }.onFailure { AppLog.writeOut("[Anmeldung] password not kept: ${it.javaClass.simpleName}") }
        }
    }

    /** Takes a fresh session; if accounts already existed, this is a switch. [refused]: the address of the "Neu anmelden nötig" row it came from.
     *  The core says under which address it is recorded: a known one stays while its server answers from a new one, since downloads and
     *  settings hang on it. That one session goes everywhere below.
     *  `false` when the sign-in could not be saved (a full disk): then nothing changed, and the caller says so. */
    suspend fun sessionRecord(session: String, refused: String? = null): Boolean {
        val before = store.accounts
        var kept = session
        if (!accountsChange { all ->
            kept = settled(session, refused, all.orEmpty())
            // Headers typed for this sign-in are registered under the kept address by now.
            if (kept != session) storeOwnHeaders()
            KernRules.bundleRecord(kept, all.orEmpty())
        }) return false
        passwordKeep(session, kept)
        val bundle = store.accounts.orEmpty()
        fun adopt() {
            // The core does not see this app's own list: its row for this server (or the one tapped, which may have moved) is done.
            runCatching {
                val s = org.json.JSONObject(kept)
                val done = listOfNotNull(s.optString("serverURL"), refused).filter { it.isNotEmpty() }
                rk.forgetSignIn(s.optString("kind").ifEmpty { "jellyfin" }, done)
                waitedInVain(done)
            }.onFailure { AppLog.writeOut("[Anmeldung] forgetSignIn failed: $it") }
            rk.sessionSet(kept)
            // Signed out and in again within one run, a Plex account even with the same token: its pages are kept again.
            rk.account()?.let { runCatching { rk.core().cacheSignedIn(it) } }
            if (before != null) afterSwitch() else { tvShelfForget(); settingsSync.scopeProfileSlots(); settings.reloadAll(); accountPreGiftFetch() }
        }
        // A further account plays the switch motion on the phone, like iPhone. The first sign-in adopts at
        // once: the main view is built right after it and needs the session.
        val account = if (before != null && !isTv) runCatching { signedInAccount(bundle) }.getOrNull() else null
        if (account == null || !AccountSwitchTransition.startSignIn(this, account.first, account.second, account.third, ::adopt)) adopt()
        return true
    }

    /** Identifier, name and picture of the active account of a bundle. */
    private fun signedInAccount(bundle: String): Triple<String, String, String?>? {
        val cards = org.json.JSONArray(KernRules.bundleOverview(bundle))
        for (i in 0 until cards.length()) {
            val card = cards.getJSONObject(i)
            if (!card.getBoolean("aktiv")) continue
            val accounts = card.getJSONArray("konten")
            for (j in 0 until accounts.length()) {
                val e = accounts.getJSONObject(j)
                if (e.getBoolean("aktiv")) return Triple(e.getString("kennung"), e.getString("name"), if (e.isNull("bild")) null else e.getString("bild"))
            }
        }
        return null
    }

    /**
     * **An open player ends before account switch and sign-out**, also in the small window. The core
     * is one per process: if the tick kept running, progress and stop would go out with the new
     * account's session. The player observes the counter, still reports the stop with the old
     * account and closes; the wait for that report is capped at 4 s.
     */
    val playerClose = androidx.compose.runtime.mutableIntStateOf(0)

    private suspend fun playbackPreSwitchEnd() {
        playSlot.dropWaiting()
        if (play.value == null) return
        val before = playbackEnded.intValue
        playerClose.intValue++
        AppLog.writeOut("Kontowechsel: offener Player wird zuerst beendet")
        kotlinx.coroutines.withTimeoutOrNull(4000) {
            androidx.compose.runtime.snapshotFlow { playbackEnded.intValue }.first { it != before }
        }
    }

    /** **A switch does not sign out**; the abandoned account stays valid for the way back. */
    fun switchAccount(identifier: String) { run.launch { switchAccountNow(identifier) } }

    /** [switchAccount], and whether it could be saved. If not, the account before stays and a short message says so, as on iPhone. */
    suspend fun switchAccountNow(identifier: String): Boolean {
        playbackPreSwitchEnd()
        if (activeAccountId().let { it.isEmpty() || it == identifier }) return true
        if (!accountsChange { list -> list?.let { KernRules.bundleSwitch(it, identifier) } }) {
            AppLog.writeOut("[Konten] switch not saved")
            sayShort(de.paulherter.swiftly.shared.translated("Das hat nicht geklappt."))
            return false
        }
        KernRules.bundleActive(store.accounts.orEmpty()).let { rk.sessionSet(it) }
        afterSwitch()
        return true
    }

    /** `Store.accountsChange` off the main thread, never left half way: a page that closes meanwhile does not stop it. */
    private suspend fun accountsChange(make: (String?) -> String?): Boolean =
        kotlinx.coroutines.withContext(kotlinx.coroutines.NonCancellable + kotlinx.coroutines.Dispatchers.IO) { store.accountsChange(make) }

    private fun sayShort(text: String) = android.widget.Toast.makeText(this, text, android.widget.Toast.LENGTH_LONG).show()

    /**
     * **Sign-out affects only the current account**; the phone asks first (`ProfilePage`), the TV does not, as on Apple TV. If others
     * remain, the next becomes current; if it was the last, go back to server selection.
     */
    fun signOff() {
        val leaving = activeAccountId()
        run.launch { signOutNow(leaving) }
    }

    private fun activeAccountId(): String = store.accounts?.let { KernRules.bundleActiveId(it) }.orEmpty()

    /**
     * Signs out [leaving] only: two ways may ask for the same account at once, and the second must not take the next one. `false` when
     * it could not be saved: the account is still signed in, here and at the server, and a short message says so (F-142).
     * [refused]: the server no longer took the sign-in; the row "sign in again" stays, and with it the server's own headers.
     */
    private suspend fun signOutNow(leaving: String, refused: Boolean = false): Boolean {
        playbackPreSwitchEnd()
        if (activeAccountId() != leaving) return true
        val password = seerrPasswordSource()
        val session = rk.account()
        // The stored Home preview of this account goes with it (`HomeStore::delete`).
        StartPreview.delete(this)
        val whole = kotlinx.coroutines.withContext(kotlinx.coroutines.Dispatchers.IO) { store.accountsWhole() }
        if (activeAccountId() != leaving) return true
        val left = listedAccounts(whole ?: store.accounts).firstOrNull { it.id == leaving }
        // First saved, then told to the server: a sign-out that is not kept must not take the token with it.
        if (!kotlinx.coroutines.withContext(kotlinx.coroutines.Dispatchers.IO) { store.accountsAfterSignOut(leaving) }) {
            sayShort(de.paulherter.swiftly.shared.translated("Das hat nicht geklappt."))
            return false
        }
        // The TV home screen too, before the server is told; a load that still gets an answer from this account's session writes nothing.
        tvShelfForget(leaving = true)
        // The stored account password for Seerr goes with the account; one that only has to sign in again keeps it.
        if (!refused) password?.forget()
        val rest = store.accounts.orEmpty()
        val next = activeAccountId()
        // At once: the server may take long to answer, and the app may end meanwhile. The headers go after it, the sign-out itself needs them.
        if (left != null) forgetSignedOut(left, whole, session, headers = refused, told = false)
        // Only the session of the account that leaves: another one may be in front by now.
        if (rk.account() == session) runCatching { kotlinx.coroutines.withContext(kotlinx.coroutines.Dispatchers.IO) { rk.signOff().await() } }
        if (left != null) forgetSignedOut(left, whole, session, headers = refused, told = true)
        // Another account was chosen while the server was told: it has its session already.
        if (activeAccountId() != next) return true
        rk.sessionClear()
        if (rest.isEmpty()) {
            clearIntermediates()
            signedOut.intValue++
        } else {
            KernRules.bundleActive(rest).let { rk.sessionSet(it) }
            afterSwitch()
        }
        return true
    }

    /**
     * Deletes what the device still held of a signed-out account ([SignedOutServer]), its cache and the pictures of a server nobody is at.
     * [headers]: the account was refused and signs in again; they and what it has at Seerr stay, as they do while another account waits for its new sign-in there ([waitsForSignIn]).
     * [told]: the server had its answer; until then the headers are only noted, for the next start ([headersOfNobody]).
     */
    private suspend fun forgetSignedOut(left: ListedAccount, before: String?, session: de.paulherter.swiftly.rustcore.AccountRef?, headers: Boolean, told: Boolean) =
        kotlinx.coroutines.withContext(kotlinx.coroutines.NonCancellable + kotlinx.coroutines.Dispatchers.IO) {
            val stay = headers || runCatching { waitsForSignIn(left.server, rk.unreadableAccounts().rows) }.getOrDefault(true)
            val last = runCatching {
                signedOutServer()
                    .forget(left, before, store.accounts, keepHeaders = stay || !told, refused = headers, waiting = stay)
            }.onFailure { AppLog.writeOut("[Konten] sign-out: not everything deleted: ${it.javaClass.simpleName}") }.getOrDefault(false)
            if (session != null && listedAccounts(store.accounts).none { it.id == left.id }) runCatching {
                rk.core().cacheForget(session)
                // Back meanwhile: a sign-in stores the account first and opens its cache then, so one of the two sees the other.
                if (listedAccounts(store.accounts).any { it.id == left.id }) rk.core().cacheSignedIn(session)
            }
            if (!headers) runCatching { store.keepSeerr(rk.core()) }
            if (told) store.forget(HEADERS_LEAVING) else if (last && !stay) store.rememberQuietly(HEADERS_LEAVING, left.address)
            WhoWatches.wallForget(this@SwiftlyApplication)
            if (last) runCatching { coil3.SingletonImageLoader.get(this@SwiftlyApplication).let { it.memoryCache?.clear(); it.diskCache?.clear() } }
            Unit
        }

    private fun signedOutServer() =
        SignedOutServer(store.plain, SharedStringPrefs(getSharedPreferences("swiftly-core", MODE_PRIVATE)), store.secrets) { ownHeadersSafe("[]", it) }

    /** After a sign-in took the rows of [addresses] away ([SignedOutServer.waitedInVain]). */
    private fun waitedInVain(addresses: List<String>) {
        run.launch(kotlinx.coroutines.NonCancellable + kotlinx.coroutines.Dispatchers.IO) {
            runCatching {
                val now = store.accountsWhole() ?: return@launch
                val rows = rk.unreadableAccounts().rows
                addresses.forEach { signedOutServer().waitedInVain(it, now, rows) }
                store.keepSeerr(rk.core())
            }.onFailure { AppLog.writeOut("[Konten] what a waiting account left stays: ${it.javaClass.simpleName}") }
        }
    }

    /** At the start: the app ended while the last sign-out of a server still waited for its answer; its own headers go now. */
    internal fun headersOfNobody() {
        val address = store.rememberValue(HEADERS_LEAVING) ?: return
        if (!store.accountsReadable()) return
        if (listedAccounts(store.accounts).none { it.address.lowercase().trimEnd('/') == address.lowercase().trimEnd('/') }) ownHeadersSafe("[]", address)
        store.forget(HEADERS_LEAVING)
    }

    /** What belongs to an account is gone after the switch; `accountSwitch` rebuilds the main view. */
    private fun afterSwitch() {
        clearIntermediates()
        accountPreGiftFetch()
        // Before the pages are built anew: the start page takes the titles on this device with its first load.
        downloads.accountSet(accountId())
        accountSwitch.intValue++
        run.launch { serverNameLoad() }
    }

    /** The Live TV page may be built already: it takes over what another device hid. */
    fun hiddenChannelsTaken() {
        LiveStore.made(this)?.hiddenTaken()
        de.paulherter.swiftly.tv.TvLiveHolder.model?.hiddenTaken()
    }

    private fun clearIntermediates() {
        // The socket belongs to the previous account; the main view starts it for the new one.
        run.launch { runCatching { rk.remoteControlEnd().await() } }
        startRails = null
        settingsSync.scopeProfileSlots()
        settings.reloadAll()
        LiveStore.made(this)?.hiddenTaken()
        libraries.clear(); titleCache.clear(); seriesCache.clear(); episodesCache.clear(); peopleCache.clear(); peopleLater.clear()
        serverName.value = null
        watchlist.forget()
        search.forget()
        // Mirrors `AppModel.afterSwitch`/sign-out on Apple, `Shelf.leeren()`. Otherwise Watch Next
        // on the TV home screen keeps showing the previous account's films and series, visible to
        // everyone in the room.
        tvShelfForget()
    }

    /** The Watch Next entries on the TV home screen. */
    internal val tvShelf by lazy { de.paulherter.swiftly.tv.TvContinueWatchingShelf(this) }

    /** At the start. An account list that cannot be read right now is not an empty one, as in [headersOfNobody]. */
    internal fun tvShelfStart() {
        if (isTv) run.launch(kotlinx.coroutines.Dispatchers.IO) {
            runCatching { tvShelf.start { activeAccountId().ifEmpty { if (store.accountsReadable()) "" else null } } }
        }
    }

    /** Before a home load on TV: whose rows it brings. `null`: they do not go to the home screen. */
    internal fun tvShelfTurn(): de.paulherter.swiftly.tv.TvContinueWatchingShelf.Turn? = if (isTv) activeAccountId().ifEmpty { null }?.let(tvShelf::turn) else null

    /** Rows of a load go to the home screen, off the main thread and without holding up the page: the pictures are fetched for it. */
    internal fun tvShelfUpdate(turn: de.paulherter.swiftly.tv.TvContinueWatchingShelf.Turn?, rails: List<Rail>) {
        if (turn != null) run.launch(kotlinx.coroutines.Dispatchers.IO) { runCatching { tvShelf.update(turn, rails) } }
    }

    private fun tvShelfForget(leaving: Boolean = false) {
        if (!isTv) return
        tvShelf.forget(leaving)
        run.launch(kotlinx.coroutines.Dispatchers.IO) { runCatching { tvShelf.settle() } }
    }

    companion object {
        /**
         * **Read from the build, not maintained by hand.**
         * The version was hard-coded while `versionName` in `build.gradle.kts` moved on. Settings then
         * showed a wrong version, and the same value was sent to the Jellyfin server as client version.
         * Two places for one number drift apart.
         */
        val BuildConfigVersion: String = BuildConfig.VERSION_NAME
        /** `Version.row` on iOS. */
        val VersionRow: String =
            "Swiftly Player ${BuildConfig.VERSION_NAME} (${BuildConfig.BUILD_NUMBER})"
        /** Same key as in `UserDefaults` on iOS. */
        const val PendingReports = "nachmeldungen"
        const val MESSAGE_RIGHT_ASKED = "meldungsrechtGefragt"
        /** One entry for all servers: the whole table from `OwnHeaders`, same name as in the keychain. */
        const val OwnHeaders = "eigenkoepfe"
        /** The address whose own headers go once its last sign-out is through. */
        const val HEADERS_LEAVING = "eigenkoepfeGehen"
    }
}

/**
 * **Platform storage**, counterpart to Keychain and UserDefaults on Apple.
 * The session format comes from the package; this only stores.
 */
class Store(context: Context) : SettingsBacking {
    private val prefs = context.getSharedPreferences("swiftly", Context.MODE_PRIVATE)
        .also { de.paulherter.swiftly.rustcore.host.AndroidSettingsStore.migrate(de.paulherter.swiftly.rustcore.host.SharedStringPrefs(it)) }

    /**
     * **The one secret store of the process.** The core gets this same instance (`RustKern.core`): the account bundle
     * (`konten.tresor`), the session and the other secrets have one sealer, one Keystore key (created once, under a lock) and one
     * cache of what was decrypted. Before, `Vault` here and the core's own `AndroidSecretStore` each sealed, each created the key on
     * first use and each cached its own copy, so one wrote what the other could not read ("Dein Konto … konnte nicht gelesen werden").
     * Decrypts once, not on every read (a Keystore call each, 13 on the main thread at cold start).
     */
    val secrets = AndroidSecretStore(SharedStringPrefs(prefs), GcmSealer.keystore())

    /** `null` when absent or unreadable (the store keeps an unreadable value as `.defekt` before anything replaces it). */
    private fun vaultValue(name: String): String? = try { secrets.get(name) } catch (_: SecretException) { null }

    private fun vaultSet(name: String, value: String?) { if (value == null) secrets.remove(name) else secrets.set(name, value) }

    /**
     * **Encrypted in the Android Keystore**, counterpart to the keychain. An old plaintext session
     * is migrated and deleted on first read by the secret store; nobody has to sign in again.
     */
    var session: String?
        get() = vaultValue("sitzung")
        set(value) = vaultSet("sitzung", value)

    private val stored = StoredAccounts(secrets, secrets::flush)

    /** See [clearStraySeerrPasswords]. */
    fun clearStraySeerr(core: de.paulherter.swiftly.rustcore.Core) = clearStraySeerrPasswords(core, secrets, stored)
    /** See [keepSeerrAnswers]. */
    fun keepSeerr(core: de.paulherter.swiftly.rustcore.Core) = keepSeerrAnswers(core, secrets, stored)

    /** The app's own account list ([StoredAccounts]). */
    var accounts: String?
        get() = stored.read()
        set(value) = stored.write(value)

    /**
     * Signs [leaving] out. `false` when it could not be saved; then everything is as before. The single
     * session of old builds goes with the last account, or the next start would take it in again. Not on the main thread.
     */
    fun accountsAfterSignOut(leaving: String): Boolean {
        var single: String? = null
        val kept = stored.change { list ->
            val rest = list?.let { KernRules.bundleRemoved(it, leaving) }?.ifEmpty { null }
            if (rest == null) session?.let { single = it; session = null }
            rest
        }
        if (!kept) single?.let { try { session = it } catch (_: SecretException) { } }
        return kept
    }

    /** The list when every part of it can be read, else `null` ([StoredAccounts.whole]). */
    fun accountsWhole(): String? = stored.whole()
    /** Whether [accounts] is everything there is, also when it is empty. */
    fun accountsReadable(): Boolean = stored.readable()

    /** Changes the account list; `false` when that could not be saved, then it is as before. Not on the main thread. */
    fun accountsChange(make: (String?) -> String?): Boolean = stored.change(make)

    /** The plain entries of this file, for moves that are no change of the user's. */
    val plain: de.paulherter.swiftly.rustcore.host.StringPrefs = SharedStringPrefs(prefs)

    fun vaultRead(key: String): String? = vaultValue(key)
    fun vaultWrite(key: String, value: String?) = vaultSet(key, value)

    var lastServer: String?
        get() = prefs.getString("letzterServer", null)
        set(value) { prefs.edit().putString("letzterServer", value).apply() }

    /** Sort order, filter, selected library; same keys as in UserDefaults on Apple. */
    override fun rememberValue(key: String): String? = prefs.getString(key, null)
    /** A write that is not a change of the user's (moves by the core's rules): the settings sync is not told. */
    fun rememberQuietly(key: String, value: String) { prefs.edit().putString(key, value).apply() }
    fun forget(key: String) { prefs.edit().remove(key).apply() }
    /** A removal that is a change of the user's: the settings sync is told, like after `remember`. */
    fun forgetSynced(key: String) { forget(key); onChange?.invoke(key) }
    override fun remember(key: String, value: String) { prefs.edit().putString(key, value).apply(); onChange?.invoke(key) }
    /** Told after every `remember`; the settings sync watches its keys through it. */
    @Volatile var onChange: ((String) -> Unit)? = null

    /** The settings as the core's settings pages read and write them: what is set there is the user's change, like after [remember]. */
    fun forCore() = de.paulherter.swiftly.rustcore.host.AndroidSettingsStore(plain) { onChange?.invoke(it) }

    fun devicesIdentifier(): String = prefs.getString("de.paulherter.swiftly.deviceID", null)
        ?: UUID.randomUUID().toString().also { prefs.edit().putString("de.paulherter.swiftly.deviceID", it).apply() }
}
