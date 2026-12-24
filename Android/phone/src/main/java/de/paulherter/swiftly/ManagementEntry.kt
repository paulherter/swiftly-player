package de.paulherter.swiftly

import de.paulherter.swiftly.rustcore.HubSection
import de.paulherter.swiftly.rustcore.HubSectionKind
import de.paulherter.swiftly.rustcore.ProfileEntry
import de.paulherter.swiftly.rustcore.ProfileEntryKind
import de.paulherter.swiftly.rustcore.ServerKind
import de.paulherter.swiftly.shared.translated
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

/**
 * **The one Profile entry for requests, reports and the server**, as the core decides it (`SeerrHub.profileEntry`):
 * "Verwaltung" for an administrator, "Meine Anfragen" for everyone else with Seerr, nothing without either. Phone and TV
 * both ask here; the page behind it ([ManagementHubPage], `TvManagementPage`) draws the core's sections as tabs.
 * Mirrors `ManagementEntryFlow` (Sources/Shared/ServerAdminHost.swift).
 */
object ManagementEntry {
    /** The last answer per account, so a page that opens later (the hub) has its title and sections in the first frame. */
    private val lastEntries = mutableMapOf<String, ProfileEntry?>()

    fun last(app: SwiftlyApplication): ProfileEntry? = synchronized(lastEntries) { lastEntries[app.accountId()] }

    /** Asks the server (administrator) and Seerr (rights, counts) and keeps the answer. Call from any thread. */
    suspend fun load(app: SwiftlyApplication): ProfileEntry? = withContext(Dispatchers.IO) {
        val key = app.accountId()
        val account = app.rk.account()
        val entry = try {
            if (account == null) null else {
                val administrator = account.serverKind == ServerKind.JELLYFIN &&
                    (try { app.rk.core().isAdministrator(account) } catch (e: CancellationException) { throw e } catch (_: Exception) { false })
                val hub = app.seerr.ready().hub()
                if (app.seerrConnected.value) {
                    // The account is read once even when several screens ask at the same time (single-flight in the core).
                    if (hub.ensureAvailable()) hub.refreshCounts()
                }
                ManagementWords.set(hub.adminWords())
                hub.profileEntry(account.serverKind, administrator)
            }
        } catch (e: CancellationException) { throw e } catch (_: Exception) { null }
        synchronized(lastEntries) { lastEntries[key] = entry }
        entry
    }

    /**
     * [load], then the core's entry again after every change of its counts or rights (a verdict, a withdrawal, a new request),
     * until the caller leaves or the account or the connection is another one. [apply] runs on the caller's thread.
     */
    suspend fun follow(app: SwiftlyApplication, apply: (ProfileEntry?) -> Unit) {
        val key = app.accountId()
        apply(load(app))
        val account = app.rk.account() ?: return
        val administrator = account.serverKind == ServerKind.JELLYFIN && withContext(Dispatchers.IO) {
            try { app.rk.core().isAdministrator(account) } catch (e: CancellationException) { throw e } catch (_: Exception) { false }
        }
        val hub = try { withContext(Dispatchers.IO) { app.seerr.ready().hub() } } catch (e: CancellationException) { throw e } catch (_: Exception) { return }
        while (app.accountId() == key && app.seerr.hub() === hub) {
            // Version first, entry second: a change between the two is not missed.
            val seen = hub.version()
            // A connection that is not signed in would take the Seerr sections away: what stands stays.
            if (hub.available()) hub.profileEntry(account.serverKind, administrator)?.let { next ->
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
