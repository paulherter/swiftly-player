package de.paulherter.swiftly

import de.paulherter.swiftly.rustcore.HubSection
import de.paulherter.swiftly.rustcore.HubSectionKind
import de.paulherter.swiftly.rustcore.ProfileEntry
import de.paulherter.swiftly.rustcore.ProfileEntryKind
import de.paulherter.swiftly.rustcore.ServerKind
import de.paulherter.swiftly.shared.translated
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/**
 * Whether an account administers its server, as the server last said. Without an answer now (away, a timeout, an expired sign-in) the
 * last one stands and the question stays open: no answer is not "no".
 */
internal class AdministratorAnswers(private val firstWaitMs: Long = 5_000, private val lastWaitMs: Long = 60_000) {
    private val known = mutableMapOf<String, Boolean>()
    private val unanswered = mutableSetOf<String>()

    /** Asks for the account [key]; without an answer what the server said last, `null` when it never said anything. */
    suspend fun ask(key: String, question: suspend () -> Boolean): Boolean? {
        val answer = try { question() } catch (e: CancellationException) { throw e } catch (_: Exception) { null }
        return synchronized(known) {
            if (answer == null) unanswered += key else { unanswered -= key; known[key] = answer }
            known[key]
        }
    }

    fun last(key: String): Boolean? = synchronized(known) { known[key] }

    /** Asks once more in a while, each time later, until the server has answered or the page no longer [shows] this account. */
    suspend fun askAgain(key: String, shows: () -> Boolean, ask: suspend () -> Unit) {
        var wait = firstWaitMs
        while (synchronized(known) { key in unanswered }) {
            delay(wait)
            if (!shows()) return
            ask()
            wait = (wait * 2).coerceAtMost(lastWaitMs)
        }
    }

    companion object {
        /** What the page shows: the [fresh] entry, but the [last] one while nobody knows whether the account is an [administrator]. */
        fun <T : Any> shown(administrator: Boolean?, fresh: T?, last: T?): T? = if (administrator == null) last ?: fresh else fresh
    }
}

/**
 * **The one Profile entry for requests, reports and the server**, as the core decides it (`SeerrHub.profileEntry`):
 * "Verwaltung" for an administrator, "Meine Anfragen" for everyone else with Seerr, nothing without either. Phone and TV
 * both ask here; the page behind it ([ManagementHubPage], `TvManagementPage`) draws the core's sections as tabs.
 * Mirrors `ManagementEntryFlow` (Sources/Shared/ServerAdminHost.swift).
 */
object ManagementEntry {
    /** The last answer per account, so a page that opens later (the hub) has its title and sections in the first frame. */
    private val lastEntries = mutableMapOf<String, ProfileEntry?>()

    private val administrators = AdministratorAnswers()

    /** Whether the account in front administers its server, without an answer as the server said last; `null`: it never said. */
    suspend fun administrator(app: SwiftlyApplication): Boolean? = withContext(Dispatchers.IO) {
        val account = app.rk.account() ?: return@withContext null
        if (account.serverKind != ServerKind.JELLYFIN) false else administrators.ask(app.accountId()) { app.rk.core().isAdministrator(account) }
    }

    /** Asks again while the account [key] is in front and the server has not said it; [ask] is the page's own question. */
    suspend fun askAgain(app: SwiftlyApplication, key: String, ask: suspend () -> Unit) = administrators.askAgain(key, { app.accountId() == key }, ask)

    fun last(app: SwiftlyApplication): ProfileEntry? = synchronized(lastEntries) { lastEntries[app.accountId()] }

    /** Asks the server (administrator) and Seerr (rights, counts) and keeps the answer. Call from any thread. */
    suspend fun load(app: SwiftlyApplication): ProfileEntry? = withContext(Dispatchers.IO) {
        val key = app.accountId()
        val account = app.rk.account()
        val before = synchronized(lastEntries) { lastEntries[key] }
        val entry = try {
            if (account == null) null else {
                val administrator = administrator(app)
                val hub = app.seerr.ready().hub()
                if (app.seerrConnected.value) {
                    // The account is read once even when several screens ask at the same time (single-flight in the core).
                    if (hub.ensureAvailable()) hub.refreshCounts()
                }
                ManagementWords.set(hub.adminWords())
                AdministratorAnswers.shown(administrator, hub.profileEntry(account.serverKind, administrator ?: false), before)
            }
        } catch (e: CancellationException) { throw e } catch (_: Exception) { before }
        synchronized(lastEntries) { lastEntries[key] = entry }
        entry
    }

    /**
     * [load], then the core's entry again after every change of its counts or rights (a verdict, a withdrawal, a new request),
     * until the caller leaves or the account or the connection is another one. A server that did not say whether the account
     * administers it is asked again. [apply] runs on the caller's thread.
     */
    suspend fun follow(app: SwiftlyApplication, apply: (ProfileEntry?) -> Unit) = coroutineScope {
        val key = app.accountId()
        apply(load(app))
        launch {
            administrators.askAgain(key, { app.accountId() == key }) {
                val entry = load(app)
                if (app.accountId() == key) apply(entry)
            }
        }
        followChanges(app, key, apply)
    }

    private suspend fun followChanges(app: SwiftlyApplication, key: String, apply: (ProfileEntry?) -> Unit) {
        val account = app.rk.account() ?: return
        val hub = try { withContext(Dispatchers.IO) { app.seerr.ready().hub() } } catch (e: CancellationException) { throw e } catch (_: Exception) { return }
        while (app.accountId() == key && app.seerr.hub() === hub) {
            // Version first, entry second: a change between the two is not missed.
            val seen = hub.version()
            // A connection that is not signed in would take the Seerr sections away: what stands stays.
            if (hub.available()) hub.profileEntry(account.serverKind, administrators.last(key) ?: false)?.let { next ->
                synchronized(lastEntries) { lastEntries[key] = next }
                apply(next)
            }
            try { withContext(Dispatchers.IO) { hub.changed(seen) } } catch (e: CancellationException) { throw e } catch (_: Exception) { return }
        }
    }

    /** The count mark of the row: what waits for a manager; the own requests show none. */
    fun mark(entry: ProfileEntry): Int = if (entry.kind == ProfileEntryKind.ADMIN) entry.count.toInt() else 0

    /** The sections this app can draw today (the others stay unlisted rather than empty): all of them: requests (own list or the manager's queue), reports, server. */
    fun drawn(entry: ProfileEntry): List<HubSection> = entry.sections

    fun tabLabel(s: HubSection): String = if (s.count > 0) "${s.title} ${s.count}" else s.title

    val destination get() = Destination("verwaltung", translated("Verwaltung"), "Verwaltung")

    /** Set by Start's "Wartet auf dich" before it opens [destination]: the page shows the admin queue (iOS `SeerrAdminRoute`), not the hub. */
    @Volatile private var queueNext = false
    fun openQueue(open: (Destination) -> Unit) { queueNext = true; open(destination) }
    fun takeQueue(): Boolean = queueNext.also { queueNext = false }
}
