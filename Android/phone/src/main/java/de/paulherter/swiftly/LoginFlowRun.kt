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
import de.paulherter.swiftly.rustcore.ServerKind as CoreKind
import de.paulherter.swiftly.rustcore.WhoUserInfo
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
 * draws [state], nothing else. Jellyfin and Emby run here (Emby through the facade's Emby calls); Plex keeps its own page.
 */
class LoginFlowRun(
    private val app: SwiftlyApplication,
    entry: LoginFlowEntry,
    private val scope: CoroutineScope,
    private val finished: () -> Unit,
) {
    private val flow = LoginFlowModel(entry, java.util.Locale.getDefault().language)
    var state: LoginFlowState by mutableStateOf(flow.state()); private set

    /** "Erweitert": headers for a service in front of the server; sent with the address check. */
    var headers: String = "[]"
    private var coreHeaders = 0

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

    private var server: String = ""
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

    fun close() { ticker?.cancel(); waiting?.cancel(); runCatching { app.rk.onboardingCancel() } }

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
        state = flow.send(intent)
        for (effect in flow.takeEffects()) run(effect)
        syncTicker()
    }

    /** The Quick Connect code beside "Wer schaut?" and the password (TV): the core starts and stops fetching it. */
    fun setSideCode(on: Boolean) {
        state = flow.setSideCode(on)
        for (effect in flow.takeEffects()) run(effect)
        syncTicker()
    }

    private fun run(effect: LoginFlowEffect) {
        when (effect) {
            is LoginFlowEffect.CheckAddress -> scope.launch {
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
                if (s != null) { app.sessionRecord(s); finished() } else send(LoginFlowIntent.AdoptFailed)
            }
            else -> Unit  // the Plex effects: Plex signs in on its own page
        }
    }

    private suspend fun check(mark: ULong, url: String) {
        try {
            val o = JSONObject(withContext(Dispatchers.IO) {
                if (newServer) app.rk.onboardingConnect(url, headers).await() else app.rk.linkUp(url, headers).await()
            })
            // The core asks about http for a public host; the flow asks the question itself, from the typed reason of the https attempt.
            if (InsecureAsk.from(o) != null) { send(LoginFlowIntent.CheckedFailed(mark, app.rk.takeFailedError() ?: LoginFlowError.Network(-2200))); return }
            if (headers != "[]") app.storeOwnHeaders()
            server = url
            send(LoginFlowIntent.CheckedOk(mark, CoreKind.JELLYFIN, o.getString("name"), o.optString("version").ifEmpty { null }))
            val users = runCatching {
                JSONArray(withContext(Dispatchers.IO) { app.rk.publicUser(newServer).await() }).let { a ->
                    (0 until a.length()).map { a.getJSONObject(it) }.map {
                        WhoUserInfo(it.getString("kennung"), it.getString("name"), it.optString("bild").ifEmpty { null }.takeIf { b -> b != "null" }, false)
                    }
                }
            }.getOrDefault(emptyList())
            send(LoginFlowIntent.UsersLoaded(users))
            send(LoginFlowIntent.QuickOffered(true))
        } catch (e: CancellationException) { throw e } catch (e: Throwable) {
            send(LoginFlowIntent.CheckedFailed(mark, map(e)))
        }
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
                    if (headers != "[]") app.storeOwnHeaders()
                    server = o.fieldText("adresse")?.takeIf { it.isNotEmpty() } ?: url
                    send(LoginFlowIntent.CheckedOk(mark, CoreKind.EMBY, o.getString("name"), o.optString("version").ifEmpty { null }))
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
        if (typed != null && (signIn || typed !is LoginFlowError.Http)) return typed
        if (e is java.net.UnknownHostException || e is java.net.ConnectException || e is java.net.SocketTimeoutException) {
            return LoginFlowError.Network(-1004)
        }
        android.util.Log.d("LoginFlowRun", "unclassified failure " + e.javaClass.name + ": " + e.message)
        return LoginFlowError.Other(e.message?.takeIf { it.isNotBlank() } ?: "")
    }
}
