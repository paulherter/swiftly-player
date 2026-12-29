package de.paulherter.swiftly

import de.paulherter.swiftly.rustcore.Core
import de.paulherter.swiftly.rustcore.SeerrMode
import de.paulherter.swiftly.rustcore.SeerrMoveEnd
import de.paulherter.swiftly.rustcore.SeerrMoveStart
import de.paulherter.swiftly.rustcore.SeerrPasswordSource
import de.paulherter.swiftly.rustcore.SeerrSetupScreen
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONObject

/**
 * The setting that says whose Seerr account the profile uses; the core's `own_account_slot`. "true": another one than the media
 * server account's own (e-mail and password, say), which then does not sign in to that Seerr by itself. "false": its own. Without it
 * nobody noted it (a session from before), see `SwiftlyApplication.seerrAsksFirst`.
 */
fun seerrOwnAccountSlot(server: String, user: String): String = "seerrOwnAccount|$server|" + user.trim().lowercase()

/** The setting that says the core's check recognised a Swiftly Engine at [server] (`EngineMark` on Apple). */
internal fun seerrEngineMark(server: String): String = "engineServer|$server"

/** What [SeerrHttpsMove] reads and keeps for the active account (the app; a plain object in the tests). */
interface SeerrMoveState {
    /** The media server's address. */
    val server: String
    /** The stored session as [SeerrScreens.accessOf] writes it. */
    val session: String?
    /** Where Seerr is for this server (the core's JSON). */
    val config: String?
    val mode: SeerrMode
    val user: String?
    val password: SeerrPasswordSource?
    val plexToken: String?
    /** The media server is a Swiftly Engine: it answers requests itself. */
    val engine: Boolean
    /** The person uses another Seerr account than the media server account's own, or nobody knows. Read off the main thread. */
    val ownAccount: Boolean
    /** Keeps the new session and address; not told to the settings sync ([ownDoing]). */
    fun take(session: String, config: String)
    /** Gives the session up; the stored password stays, and the settings sync is not told. */
    fun drop()
}

/**
 * At the start, for a session an earlier search left on http next to a media server on https: when Seerr is on https too,
 * the app moves there without a word, with the session itself or with the account. When Seerr there takes neither, the
 * session is given up and the Seerr page asks. No Seerr on https, or no answer: nothing changes here. The rule is the core's
 * (`Core.seerrMoveToHttps`), also that a refused account is not tried again before `Core.seerrMoveRetry`, and that no
 * request takes the session over http once Seerr is on https.
 *
 * Next to a Swiftly Engine the session of a Seerr an earlier search found gives way to the Engine itself, the same way.
 */
class SeerrHttpsMove(private val state: SeerrMoveState, private val core: () -> Core) {
    companion object {
        /** Whether [session] goes over http although the media server [media] is on https. */
        fun openNextToHttps(session: String, media: String): Boolean =
            media.startsWith("https://", true) && SeerrScreens.connectionOf(session)?.address?.trim()?.startsWith("http://", true) == true
    }

    /** Whether there is such a session ([session]: one about to be stored): only then the first requests wait. Reads the stores only. */
    fun needed(session: String? = state.session): Boolean {
        val stored = session?.let { SeerrScreens.connectionOf(it) } ?: return false
        val o = state.config?.let { runCatching { JSONObject(it) }.getOrNull() } ?: return false
        fun bare(address: String) = address.trim().trimEnd('/').lowercase()
        // As the core's `needs_engine_move`: only a Seerr the search found, never one a person typed.
        if (state.engine) return o.optString("source") == "found" && bare(stored.address) != bare(state.server) && state.mode == SeerrMode.AUTO
        return bare(state.server).startsWith("https://") && bare(stored.address).startsWith("http://") &&
            // On https already: another device found it there and the sync brought the address; the session here is still the old one.
            o.optString("source") == "found" && bare(o.optString("address")).let { it == bare(stored.address) || it.startsWith("https://") } &&
            state.mode == SeerrMode.AUTO
    }

    suspend fun run() {
        if (!needed()) return
        val before = state.session ?: return
        val stored = SeerrScreens.connectionOf(before) ?: return
        val media = state.server
        val user = state.user
        // A Seerr account of its own: only the session itself moves, the media server account does not take its place. The Engine
        // answers with the account itself.
        val end = withContext(Dispatchers.IO) {
            try {
                val own = !state.engine && state.ownAccount
                core().seerrMoveToHttps(SeerrMoveStart(media, state.mode, media, state.config, stored, user, if (own) null else state.plexToken, state.engine), if (own) null else state.password, null)
            } catch (e: CancellationException) { throw e } catch (_: Exception) { null }
        } ?: return
        // Another account, or a sign-in by hand, came in between.
        if (state.server != media || state.user != user || state.session != before) return
        when (end) {
            is SeerrMoveEnd.Moved -> state.take(SeerrScreens.accessOf(end.session.connection), end.session.serverConfig)
            SeerrMoveEnd.SignInAgain -> state.drop()
            SeerrMoveEnd.Unchanged -> Unit
        }
    }
}

/**
 * Opening the Seerr page moved the session to https ([screen]'s `info().moved`): kept as the start keeps it, not told to the
 * settings sync. `false`: nothing moved, the page keeps what it ended with itself.
 */
fun SeerrMoveState.takeMoved(screen: SeerrSetupScreen): Boolean {
    val now = screen.info()
    if (!now.moved) return false
    val connection = screen.connection() ?: return false
    take(SeerrScreens.accessOf(connection), now.serverConfig ?: config ?: return false)
    return true
}

/**
 * Asks with the stored session and gives the answer back only when it is still about it: [stored] is read before and after
 * (the profile's slot and what it holds). Another session came in between: asked once more. Another profile, or changed
 * again: `null`, and nothing of the answer may be kept.
 */
suspend fun <T : Any> forStoredSession(stored: () -> Pair<String, String?>, ask: suspend (session: String?) -> T): T? {
    val first = stored()
    var read = first
    repeat(2) {
        val answer = ask(read.second)
        val now = stored()
        if (now == read) return answer
        if (now.first != first.first) return null
        read = now
    }
    return null
}

/**
 * Holds the Seerr requests of a start back until the move to https is decided, so the first ones do not still go to the http
 * address, however long that takes. Only what calls [await] waits; without a move nothing does.
 */
class SeerrStartGate {
    @Volatile private var decided: CompletableDeferred<Unit>? = null

    /** A move was needed at this start: the Start page does not hold its other rows back for Seerr. */
    @Volatile var used = false
        private set

    /** Closed when this returns; opens when [move] has ended, however it ends. */
    fun begin(scope: CoroutineScope, move: suspend () -> Unit) {
        val gate = CompletableDeferred<Unit>()
        decided = gate
        used = true
        val job = scope.launch {
            // A failed move changes nothing; the stored session goes on.
            try { move() } catch (e: CancellationException) { throw e } catch (_: Exception) { }
        }
        // Also when the page that started it is gone before it ran.
        job.invokeOnCompletion { gate.complete(Unit) }
    }

    /**
     * A session the settings sync brought for the active profile ([access], maybe one on http): when it needs
     * the move, the gate closes before [keep] stores it, and the move starts after. Without a move only [keep] runs.
     */
    fun adopt(scope: CoroutineScope, move: SeerrHttpsMove, access: String, keep: () -> Unit) {
        if (!move.needed(access)) return keep()
        val kept = CompletableDeferred<Unit>()
        begin(scope) { kept.await(); move.run() }
        try { keep() } finally { kept.complete(Unit) }
    }

    /** Waits for the last move: one that began meanwhile (the sync's after the start's) counts too. */
    suspend fun await() {
        while (true) {
            val gate = decided ?: return
            gate.await()
            if (gate === decided) return
        }
    }
}
