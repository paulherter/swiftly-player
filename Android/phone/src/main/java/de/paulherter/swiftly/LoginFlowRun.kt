package de.paulherter.swiftly

import android.os.SystemClock
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import de.paulherter.swiftly.rustcore.LoginFlowEffect
import de.paulherter.swiftly.rustcore.LoginFlowEntry
import de.paulherter.swiftly.rustcore.LoginFlowError
import de.paulherter.swiftly.rustcore.LoginFlowIntent
import de.paulherter.swiftly.rustcore.LoginFlowModel
import de.paulherter.swiftly.rustcore.LoginFlowPoll
import de.paulherter.swiftly.rustcore.LoginFlowState
import de.paulherter.swiftly.rustcore.LoginFlowStep
import de.paulherter.swiftly.rustcore.LoginPinAnswer
import de.paulherter.swiftly.rustcore.LoginPinInput
import de.paulherter.swiftly.rustcore.LoginPlexAnswer
import de.paulherter.swiftly.rustcore.LoginPlexProfile
import de.paulherter.swiftly.rustcore.LoginPlexServer
import de.paulherter.swiftly.rustcore.ServerCardInfo
import de.paulherter.swiftly.rustcore.ServerKind as CoreKind
import de.paulherter.swiftly.rustcore.WhoUserInfo
import de.paulherter.swiftly.shared.Texts
import de.paulherter.swiftly.shared.translated
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.future.await
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject

/**
 * **The host of the core's sign-in flow** (`LoginFlowModel`), twin of `Sources/Shared/LoginFlowRun.swift`.
 *
 * The core owns every step, text and transition; this class only runs the effects the core asks for (the Jellyfin
 * calls of the Android core facade) and answers with the matching intent. It keeps no flags of its own: the page
 * draws [state], nothing else. Jellyfin, Emby and Plex run here, each through the facade's own calls.
 *
 * [startKind]: the kind is known but not its address, so the flow opens on that kind's first page and Back there leaves the flow.
 */
class LoginFlowRun(
    private val app: SwiftlyApplication,
    entry: LoginFlowEntry,
    private val scope: CoroutineScope,
    private val finished: () -> Unit,
    private val startKind: CoreKind? = null,
) {
    private val flow = LoginFlowModel(entry, Texts.language)
    var state: LoginFlowState by mutableStateOf(if (startKind == null) flow.state() else flow.send(LoginFlowIntent.PickKind(startKind))); private set

    /** "Erweitert": headers for a service in front of the server; sent with the address check. */
    var headers: String = "[]"
    private var coreHeaders = 0
    /** Grows when the typed headers stay behind with the old address: the page empties its rows. */
    internal var headersLeft by mutableStateOf(0)
        private set

    /** Mirrors the typed "Erweitert" rows into the core flow (it owns the list that goes out with the address check). */
    fun syncHeaders(rows: List<HeaderRow>) {
        headers = rows.asJson()
        while (coreHeaders > 0) { coreHeaders -= 1; send(LoginFlowIntent.RemoveHeader(coreHeaders.toUInt())) }
        rows.forEachIndexed { i, r ->
            send(LoginFlowIntent.AddHeader); send(LoginFlowIntent.EditHeader(i.toUInt(), r.name, r.value))
        }
        coreHeaders = rows.size
    }

    /** A second server or account is added next to the running session: the facade's `newServer` calls. */
    private val newServer = entry != LoginFlowEntry.FirstRun && entry !is LoginFlowEntry.SignInAgain

    /** The server a "Neu anmelden nötig" row opened this flow for; its row goes even when the server has another address by now. */
    private val refused: String? = (entry as? LoginFlowEntry.SignInAgain)?.address

    /** Where the found server answers; Quick Connect signs in there. */
    internal var server: String = ""
        private set
    private var session: String? = null

    /** The signed-in account's own picture (`border` px), from the session the sign-in just produced; null without one. */
    fun helloImage(border: Long): String? =
        session?.let { runCatching { de.paulherter.swiftly.rustcore.legacyUserImage(it, border) }.getOrNull() }?.takeIf { it.isNotEmpty() }
    private var ticker: Job? = null
    private var waiting: Job? = null
    private var ticket = 0
    private var askedTicket: Int? = null
    private var outcome: LoginFlowPoll? = null
    private var code: String? = null

    fun close() {
        ticker?.cancel(); waiting?.cancel()
        if (plexUsed) { plexTurn += 1; runCatching { plex.reset() } }
        runCatching { app.rk.onboardingCancel() }
    }

    /** One step back in the core; [leave] when there is nothing earlier, or only the choice of a kind this flow never offered. */
    fun back(leave: () -> Unit) {
        val before = state.step
        send(LoginFlowIntent.Back)
        if (state.step == before || (startKind != null && state.step == LoginFlowStep.WELCOME)) leave()
    }

    /** One round of the network search: what was found so far and the addresses to leave out, answered with the grown list. Replaced by the unit test. */
    internal var searchRound: suspend (known: String, except: String) -> String =
        { known, except -> withContext(Dispatchers.IO) { app.rk.serverSearch(known, except).await() } }
    internal var searchPause: () -> Long = { app.rk.serverSearchPause() }

    /**
     * The Jellyfin servers on the local network go to the core as cards of the first page, one round after another until the caller
     * is cancelled ([SearchNetworkWhileChoosing]). Adding a server leaves out the ones that are already there: another account on
     * those is "Konto hinzufügen".
     */
    suspend fun searchNetwork() {
        val except = if (newServer) app.store.accounts?.let { KernRules.bundleServers(it) } ?: "[]" else "[]"
        var known = "[]"
        while (true) {
            // A round that fails (no network, broadcast refused) finds nothing; the next one asks again.
            try { known = searchRound(known, except) } catch (e: CancellationException) { throw e } catch (_: Exception) { }
            val list = JSONArray(known)
            val cards = (0 until list.length()).map { list.getJSONObject(it) }.map {
                val address = it.getString("adresse")
                ServerCardInfo(id = it.getString("id"), name = it.getString("name"), address = address, kind = CoreKind.JELLYFIN, version = null,
                               reachedLocal = true, https = address.startsWith("https://"), insecureBadge = false)
            }
            if (cards.any { c -> state.found.none { it.id == c.id } }) send(LoginFlowIntent.Discovered(cards))
            delay(searchPause())
        }
    }

    private var begun = false
    /**
     * Runs the effects the core queued when the flow opened (an add-account entry checks its server at once, iOS `LoginFlowRun.begin`).
     * Without it the first check never left the core and the page stayed on "Server wird geprüft". Called once the page stands.
     */
    fun begin() {
        if (begun) return
        begun = true
        for (effect in flow.takeEffects()) run(effect)
        syncTicker()
    }

    fun send(intent: LoginFlowIntent) {
        plexBefore(intent)
        state = flow.send(intent)
        for (effect in flow.takeEffects()) run(effect)
        syncTicker()
    }

    /** How this device types the profile PIN; the core words the idle line under the boxes. */
    fun setPinInput(input: LoginPinInput) { flow.setPinInput(input); state = flow.state() }

    /** The Quick Connect code beside "Wer schaut?" and the password (TV): the core starts and stops fetching it. */
    fun setSideCode(on: Boolean) {
        state = flow.setSideCode(on)
        for (effect in flow.takeEffects()) run(effect)
        syncTicker()
    }

    private fun run(effect: LoginFlowEffect) {
        when (effect) {
            is LoginFlowEffect.CheckAddress -> scope.launch {
                checking = effect.mark
                headers = JSONArray(effect.headers.map { JSONObject().put("name", it.name).put("wert", it.value) }).toString()
                if (effect.kind == CoreKind.EMBY) checkEmby(effect.mark, effect.url) else check(effect.mark, effect.url)
            }
            is LoginFlowEffect.StoreInsecure -> app.rk.insecureAnswer(effect.host, true)
            is LoginFlowEffect.Authenticate -> scope.launch {
                if (effect.kind == CoreKind.EMBY) authenticateEmby(effect.url, effect.user, effect.password)
                else authenticate(effect.url, effect.user, effect.password)
            }
            is LoginFlowEffect.StartQuickConnect -> scope.launch { startQuick() }
            is LoginFlowEffect.SignInWithQuickConnect -> scope.launch { quickSignedIn() }
            is LoginFlowEffect.PollQuickConnect -> { askedTicket = effect.ticket.toInt(); answerPoll() }
            is LoginFlowEffect.StopQuickConnect -> stopQuick()
            is LoginFlowEffect.Done -> scope.launch {
                val s = session
                if (s != null && app.sessionRecord(s, refused = refused)) finished() else send(LoginFlowIntent.AdoptFailed)
            }
            is LoginFlowEffect.StartPlexPin -> plexStart()
            is LoginFlowEffect.SearchPlexServers -> plexSearch()
            is LoginFlowEffect.CheckPlexPin -> Unit  // the digits come with `CheckPlexPinDigits`
            is LoginFlowEffect.CheckPlexPinDigits -> plexCheckPin(effect.digits)
            is LoginFlowEffect.ConnectPlexServer -> plexConnect(effect.index.toInt())
            is LoginFlowEffect.WatchPlexWait -> plexWatch(effect.ticket, effect.seconds)
        }
    }

    // MARK: Plex (the facade answers each step as JSON, `plex_sign_in/legacy.rs`)

    /** The calls to plex.tv; replaced by the unit test. */
    internal var plex: PlexCalls = PlexCalls.of(app)
    /** Between two looks for the confirmed code. */
    internal var plexPause = 1000L
    private var plexUsed = false
    /** Grows with every step that makes an answer still on its way worthless (back, another profile, another account). */
    private var plexTurn = 0
    private var plexProfile: String? = null
    /** The chosen profile is the one plex.tv answers for now; before that an unprotected one is switched to with the search. */
    private var plexSwitched = false
    /** The answer of a PIN check that passed already carries the servers. */
    private var plexServersAhead: String? = null
    /** The code is no longer waited for (confirmed, expired, failed): the phone closes the sign-in tab above the app. Called from the
     *  poll itself, because a page under that tab is stopped and draws nothing. */
    internal var plexLinkEnded: () -> Unit = {}
    private var plexServerIds: List<String> = emptyList()

    private fun plexBefore(intent: LoginFlowIntent) {
        when (intent) {
            is LoginFlowIntent.Back -> if (plexUsed) { plexTurn += 1; plex.back() }
            is LoginFlowIntent.PlexPickProfile -> { plexTurn += 1; plexProfile = intent.id; plexSwitched = false; plexServersAhead = null }
            else -> Unit
        }
    }

    /** One call; its answer counts only while the page has not moved on. A failed call goes to the core as the reason. */
    private fun plexAsk(call: suspend PlexCalls.() -> String, answer: (JSONObject) -> Unit) {
        val turn = plexTurn
        scope.launch {
            val raw = try { plex.call() } catch (e: CancellationException) { throw e } catch (e: Throwable) {
                if (turn == plexTurn) send(LoginFlowIntent.PlexAnswered(LoginPlexAnswer.Error(map(e))))
                return@launch
            }
            if (turn == plexTurn) answer(JSONObject(raw))
        }
    }

    private fun plexStart() {
        plexUsed = true; plexTurn += 1
        plexProfile = null; plexServersAhead = null
        plexAsk({ start() }) { plexAnswered(it); plexPoll() }
    }

    /** About once a second while the code is on screen; the profiles or the servers arrive inside the last answer. */
    private fun plexPoll() {
        val turn = plexTurn
        scope.launch {
            while (turn == plexTurn && state.step == LoginFlowStep.PLEX_LINK) {
                delay(plexPause)
                // Back during the pause: no question after it (F-606).
                if (turn != plexTurn || state.step != LoginFlowStep.PLEX_LINK) return@launch
                val raw = try { plex.poll() } catch (e: CancellationException) { throw e } catch (e: Throwable) {
                    if (turn == plexTurn) { send(LoginFlowIntent.PlexAnswered(LoginPlexAnswer.Error(map(e)))); plexLinkEnded() }
                    return@launch
                }
                if (turn != plexTurn) return@launch
                plexAnswered(JSONObject(raw))
                if (state.step != LoginFlowStep.PLEX_LINK) plexLinkEnded()
            }
        }
    }

    private fun plexSearch() {
        plexServersAhead?.let { ahead -> plexServersAhead = null; plexAnswered(JSONObject(ahead)); return }
        plexTurn += 1
        val profile = plexProfile
        // An unprotected profile is switched to first; the answer carries its servers.
        val switch = profile != null && !plexSwitched
        plexAsk({ if (profile != null && switch) pickProfile(profile, "") else servers() }) {
            if (switch && it.getString("step") == "servers") plexSwitched = true
            plexAnswered(it)
        }
    }

    /** How long the app waits for Plex, from the core's seconds; replaced by the unit test. */
    internal var plexPatience: suspend (seconds: UInt) -> Unit = { delay(it.toLong() * 1000) }

    /** The core ends the wait of [ticket] when its time is over: the page that says so, or the server row's mark. */
    private fun plexWatch(ticket: UInt, seconds: UInt) {
        scope.launch {
            plexPatience(seconds)
            send(LoginFlowIntent.PlexOverdue(ticket))
        }
    }

    private fun plexCheckPin(digits: String) {
        val profile = plexProfile ?: return
        val turn = plexTurn
        scope.launch {
            val raw = try { plex.pickProfile(profile, digits) } catch (e: CancellationException) { throw e } catch (e: Throwable) {
                if (turn == plexTurn) send(LoginFlowIntent.PlexAnswered(LoginPlexAnswer.Error(map(e))))
                return@launch
            }
            if (turn != plexTurn) return@launch
            when (JSONObject(raw).getString("step")) {
                "servers" -> { plexSwitched = true; plexServersAhead = raw; send(LoginFlowIntent.PlexPinAnswered(LoginPinAnswer.Ok)) }
                "pinWrong" -> send(LoginFlowIntent.PlexPinAnswered(LoginPinAnswer.Wrong))
                // Not checked at all (no network, plex.tv down): no wrong PIN, and no right one either. The core asks for it again.
                else -> plexAnswered(JSONObject(raw))
            }
        }
    }

    private fun plexConnect(index: Int) {
        val id = plexServerIds.getOrNull(index) ?: return
        plexAsk({ pickServer(id) }) { o ->
            if (o.getString("step") == "done") {
                val s = o.getString("session")
                session = s
                send(LoginFlowIntent.PlexConnected("", "", JSONObject(s).optString("userName"), JSONObject(s).optString("serverURL"), null))
            } else {
                send(LoginFlowIntent.PlexServerProbed(index.toUInt(), false))
            }
        }
    }

    /** The facade's step as the core's answer. */
    private fun plexAnswered(o: JSONObject) {
        val answer = when (o.getString("step")) {
            "waiting" -> LoginPlexAnswer.Waiting(o.fieldText("url"), o.fieldText("code"), o.optLong("secondsLeft", 0))
            "profiles" -> {
                LoginPlexAnswer.Profiles(o.fieldText("account"), o.fieldList("profiles") {
                    LoginPlexProfile(it.getString("id"), it.getString("name"), it.fieldText("image"), it.optBoolean("protected"))
                })
            }
            "servers" -> {
                val list = o.fieldList("servers") {
                    LoginPlexServer(it.getString("id"), it.getString("name"), it.fieldText("sharedBy"), it.optBoolean("local"), it.optBoolean("online", true))
                }
                plexServerIds = list.map { it.id }
                LoginPlexAnswer.Servers(o.fieldText("account"), list)
            }
            "plexUnreachable" -> LoginPlexAnswer.Unreachable
            "expired" -> LoginPlexAnswer.Expired
            else -> LoginPlexAnswer.Failed(o.fieldText("message").orEmpty())
        }
        send(LoginFlowIntent.PlexAnswered(answer))
    }

    /** The Jellyfin calls of the address check; replaced by the unit test. */
    internal var connect: suspend (url: String) -> String = { url ->
        withContext(Dispatchers.IO) { if (newServer) app.rk.onboardingConnect(url, headers).await() else app.rk.linkUp(url, headers).await() }
    }
    internal var publicUsers: suspend () -> String = { withContext(Dispatchers.IO) { app.rk.publicUser(newServer).await() } }

    /** The own headers into the vault; replaced by the unit test. */
    internal var storeHeaders: () -> Unit = { app.storeOwnHeaders() }

    /** The address check that runs now; the user list of an earlier one is dropped. */
    private var checking: ULong? = null

    private suspend fun check(mark: ULong, url: String) {
        try {
            val o = JSONObject(connect(url))
            // The core asks about http for a public host; the flow asks the question itself, from the typed reason of the https attempt.
            if (InsecureAsk.from(o) != null) { send(LoginFlowIntent.CheckedFailed(mark, app.rk.takeFailedError() ?: LoginFlowError.Network(-2200))); return }
            server = o.fieldText("adresse")?.takeIf { it.isNotEmpty() } ?: url
            if (found(mark, CoreKind.JELLYFIN, o)) return
            val users = runCatching {
                JSONArray(publicUsers()).let { a ->
                    (0 until a.length()).map { a.getJSONObject(it) }.map {
                        WhoUserInfo(it.getString("kennung"), it.getString("name"), it.optString("bild").ifEmpty { null }.takeIf { b -> b != "null" }, false)
                    }
                }
            }.getOrDefault(emptyList())
            // The newer check sends its own list; the core waits for one after every found server, an empty one too.
            if (mark != checking) return
            send(LoginFlowIntent.UsersLoaded(users))
            send(LoginFlowIntent.QuickOffered(true))
        } catch (e: CancellationException) { throw e } catch (e: Throwable) {
            send(LoginFlowIntent.CheckedFailed(mark, map(e)))
        }
    }

    /** A server answered the check: it goes to the core with the address it answers under now. `true`: under another name, the core asks first. */
    private fun found(mark: ULong, kind: CoreKind, o: JSONObject): Boolean {
        val name = o.getString("name")
        val version = o.optString("version").ifEmpty { null }
        val moved = o.optJSONObject("moved")
        send(if (moved == null) LoginFlowIntent.CheckedOk(mark, kind, name, version)
            else LoginFlowIntent.CheckedMoved(mark, kind, name, version, moved.getString("to")))
        if (moved?.optBoolean("ask") == true) return true
        if (moved?.optBoolean("ownHeaders") == false) {
            // Not the own server any more: the core has dropped what was typed for the old address.
            headers = "[]"; coreHeaders = 0; headersLeft += 1
        }
        // Typed for this check, or the ones of the old address the core has set down for the new one.
        if (headers != "[]" || moved?.optBoolean("ownHeaders") == true) storeHeaders()
        return false
    }

    /**
     * The address check of an Emby server (`embyCheck`): the server's card and its public accounts go to the core, which owns
     * the steps. Something that answers as Jellyfin goes back as Jellyfin, so the core shows its "wrong kind" step.
     */
    private suspend fun checkEmby(mark: ULong, url: String) {
        try {
            val o = JSONObject(withContext(Dispatchers.IO) { app.rk.embyCheck(url, headers).await() })
            when (o.getString("result")) {
                "ok" -> {
                    server = o.fieldText("adresse")?.takeIf { it.isNotEmpty() } ?: url
                    if (found(mark, CoreKind.EMBY, o)) return
                    send(LoginFlowIntent.UsersLoaded(o.fieldList("konten") { WhoUserInfo(it.getString("id"), it.getString("name"), it.fieldText("image"), false) }))
                    send(LoginFlowIntent.QuickOffered(false))
                }
                "notEmby" -> {
                    val found = o.fieldText("found")
                    if (found == ServerKind.Jellyfin.displayName) send(LoginFlowIntent.CheckedOk(mark, CoreKind.JELLYFIN, android.net.Uri.parse(url).host ?: url, null))
                    else send(LoginFlowIntent.CheckedFailed(mark, LoginFlowError.Other(
                        if (found != null) translated("Unter der Adresse läuft %@, kein Emby.", found) else translated("Unter der Adresse antwortet etwas, aber kein Emby."))))
                }
                "badAddress" -> send(LoginFlowIntent.CheckedFailed(mark, LoginFlowError.InvalidServerUrl))
                // The http question, the unreachable server: the typed reason the core kept.
                "insecure", "unreachable" -> send(LoginFlowIntent.CheckedFailed(mark, app.rk.takeFailedError() ?: LoginFlowError.Network(if (o.getString("result") == "insecure") -2200 else -1004)))
                else -> send(LoginFlowIntent.CheckedFailed(mark, LoginFlowError.Other(o.fieldText("message").orEmpty())))
            }
        } catch (e: CancellationException) { throw e } catch (e: Throwable) {
            send(LoginFlowIntent.CheckedFailed(mark, map(e)))
        }
    }

    /** Name and password at the Emby server the check found (`embySignIn`); the checked server leaves the core's waiting room. */
    private suspend fun authenticateEmby(url: String, user: String, password: String) {
        try {
            val s = withContext(Dispatchers.IO) { app.rk.embySignIn(user, password).await() }
            app.rk.onboardingCancel()
            session = s
            send(LoginFlowIntent.SignedInOk("", "", user, url, CoreKind.EMBY, null))
        } catch (e: CancellationException) { throw e } catch (e: Throwable) {
            send(LoginFlowIntent.SignedInFailed(map(e, signIn = true)))
        }
    }

    private suspend fun authenticate(url: String, user: String, password: String) {
        try {
            val s = withContext(Dispatchers.IO) {
                if (newServer) app.rk.onboardingSignIn(user, password).await() else app.rk.signIn(user, password).await()
            }
            session = s
            send(LoginFlowIntent.SignedInOk("", "", user, url, CoreKind.JELLYFIN, null))
        } catch (e: CancellationException) { throw e } catch (e: Throwable) {
            send(LoginFlowIntent.SignedInFailed(map(e, signIn = true)))
        }
    }

    private suspend fun startQuick() {
        try {
            val c = withContext(Dispatchers.IO) { app.rk.quickConnectStart(newServer).await() }
            code = c
            send(LoginFlowIntent.CodeStartedOk(c, ""))
            ticket++
            val mine = ticket
            askedTicket = null
            outcome = null
            waiting?.cancel()
            waiting = scope.launch {
                val result = try { withContext(Dispatchers.IO) { app.rk.quickConnectWait(newServer).await() } } catch (e: CancellationException) { throw e } catch (e: Throwable) { null }
                if (mine != ticket) return@launch
                outcome = when {
                    result == "freigegeben" -> LoginFlowPoll.Approved
                    !result.isNullOrEmpty() -> LoginFlowPoll.Gone
                    else -> LoginFlowPoll.Net
                }
                answerPoll()
            }
        } catch (e: CancellationException) { throw e } catch (e: Throwable) {
            send(LoginFlowIntent.CodeStartedFailed(map(e)))
        }
    }

    /** Sends the end of the wait once the core has asked (its ticket); a foreign ticket would be dropped. */
    private fun answerPoll() {
        val asked = askedTicket ?: return
        val answer = outcome ?: return
        askedTicket = null
        outcome = null
        send(LoginFlowIntent.CodePolled(asked.toUInt(), answer))
    }

    private suspend fun quickSignedIn() {
        try {
            val s = withContext(Dispatchers.IO) { app.rk.quickConnectSignIn(newServer).await() }
            session = s
            // Quick Connect signs in without a picked person (state.user is empty): the name comes from the account the server just
            // handed over, else the welcome said only "Hallo," (iOS LoginFlowRun.swift:189).
            val name = state.user.ifEmpty { runCatching { JSONObject(s).let { o -> o.optString("userName").ifEmpty { o.optJSONObject("session")?.optString("userName").orEmpty() } } }.getOrDefault("") }
            send(LoginFlowIntent.SignedInOk("", "", name, server, CoreKind.JELLYFIN, null))
        } catch (e: CancellationException) { throw e } catch (e: Throwable) {
            send(LoginFlowIntent.SignedInFailed(map(e, signIn = true)))
        }
    }

    private fun stopQuick() {
        waiting?.cancel(); waiting = null; askedTicket = null; outcome = null
        code?.let { app.rk.quickConnectWaitEnd(it) }
        code = null
    }

    /** The host's steady clock, once a second, only while a code is on screen. */
    private fun syncTicker() {
        if (state.code != null && ticker == null) {
            ticker = scope.launch {
                while (true) { delay(1000); send(LoginFlowIntent.CodeTick(SystemClock.elapsedRealtime() / 1000.0)) }
            }
        } else if (state.code == null) { ticker?.cancel(); ticker = null }
    }

    /** The facade's exceptions carry a finished sentence; it goes down as the core's `other` text. */
    private fun map(e: Throwable, signIn: Boolean = false): LoginFlowError {
        // The refusal's HTTP status (wrong password = 401) lives in the core; the flow picks its own text from it.
        // The typed reason lives in the core (http status, network code, certificate cause); a thrown message has lost it.
        val typed = app.rk.takeFailedError()
        // A 503 goes on as one: the core noted whether that server is starting and words it.
        if (typed != null && (signIn || typed !is LoginFlowError.Http || typed.status.toInt() == 503)) return typed
        if (e is java.net.UnknownHostException || e is java.net.ConnectException || e is java.net.SocketTimeoutException) {
            return LoginFlowError.Network(-1004)
        }
        android.util.Log.d("LoginFlowRun", "unclassified failure " + e.javaClass.name + ": " + e.message)
        return LoginFlowError.Other(e.message?.takeIf { it.isNotBlank() } ?: "")
    }
}

/** The Plex calls of the sign-in flow, each answered with the facade's JSON step. */
internal interface PlexCalls {
    suspend fun start(): String
    suspend fun poll(): String
    suspend fun pickProfile(id: String, pin: String): String
    suspend fun servers(): String
    suspend fun pickServer(id: String): String
    /** An answer still on its way (a connect, a profile switch) is dropped and saves nothing. */
    fun back()
    fun reset()

    companion object {
        fun of(app: SwiftlyApplication): PlexCalls = object : PlexCalls {
            override suspend fun start(): String = withContext(Dispatchers.IO) { app.rk.plexStartTv().await() }
            override suspend fun poll(): String = withContext(Dispatchers.IO) { app.rk.plexPoll().await() }
            override suspend fun pickProfile(id: String, pin: String): String = withContext(Dispatchers.IO) { app.rk.plexPickProfile(id, pin).await() }
            override suspend fun servers(): String = withContext(Dispatchers.IO) { app.rk.plexServers().await() }
            override suspend fun pickServer(id: String): String = withContext(Dispatchers.IO) { app.rk.plexPickServer(id).await() }
            override fun back() = app.rk.plexBack()
            override fun reset() = app.rk.plexReset()
        }
    }
}
