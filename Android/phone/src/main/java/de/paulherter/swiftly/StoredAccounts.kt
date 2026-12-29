package de.paulherter.swiftly

import de.paulherter.swiftly.rustcore.SecretException
import de.paulherter.swiftly.rustcore.SecretStore

/**
 * **The app's own account list** (the facade's combined text: every kind, `aktiveArt`), encrypted like the session. Its own key
 * `kontenGesamt`, not `konten`: `konten` is where the core keeps the Jellyfin bundle in its own form, and the core read this
 * combined text there as a damaged bundle ("Dein Konto ... konnte nicht gelesen werden", the text copied to `konten.defekt`).
 * Older installs hold the list under `konten`: moved once, on the first read. Up to 1.0.9 it was the Jellyfin accounts alone, without
 * `aktiveArt`, and 1.1.1.1 left that text as it was until the next sign-in or switch, so both forms are taken.
 *
 * **A list that cannot be read right now is not an empty one** (F-15). Accounts signed in meanwhile wait under `kontenGesamt.neu`
 * and join the list once it can be read; nothing is written over it before. A waiting entry that cannot be read either (signed in
 * before an earlier start, still locked) stays where it is, and this run writes to the next free one, `kontenGesamt.neu.2` and so on.
 */
class StoredAccounts(private val secrets: SecretStore, private val flush: () -> Boolean = { true }) {
    /** The last read failed: what the app writes next was made without the stored list. */
    private var locked = false
    /** The waiting entries this run may replace: the ones the last read found, or else the first free one. Empty: all are taken. */
    private var own = emptyList<String>()

    @Synchronized fun read(): String? {
        val list = try { secrets.get(LIST) ?: older() } catch (_: SecretException) { locked = true; return waiting() }
        locked = false
        val waiting = waiting() ?: return list
        val joined = join(list.orEmpty(), waiting)
        secrets.set(LIST, joined)
        own.forEach(secrets::remove)
        return joined
    }

    /** The list an older version left under `konten`, moved to its own key. Unreadable is thrown, like for the list itself; one that cannot be moved now is used where it is. */
    private fun older(): String? {
        val text = secrets.get(OLD)?.takeIf { KernRules.bundleActiveId(it).isNotEmpty() } ?: return null
        try { secrets.set(LIST, text) } catch (_: SecretException) { return text }
        secrets.remove(OLD)
        secrets.remove("$OLD.defekt")
        return text
    }

    /** The list when every part of it can be read, else `null`: for whoever removes what belongs to nobody in it. */
    @Synchronized fun whole(): String? {
        val list = try { read() } catch (_: SecretException) { return null }
        return list.takeIf { !locked && WAITING.all(::free) }
    }

    /** Whether every part could be read, also when nobody is signed in. */
    @Synchronized fun readable(): Boolean {
        try { read() } catch (_: SecretException) { return false }
        return !locked && WAITING.all(::free)
    }

    @Synchronized fun write(list: String?) {
        // No free entry: only new accounts are worth the first one, an entry nobody read is never just removed.
        if (locked && own.isEmpty() && list != null) own = WAITING.take(1)
        val names = if (locked) own else listOf(LIST)
        if (list == null) {
            names.forEach(secrets::remove)
            // Signed out: an older text must not sign anybody in at the next start.
            if (!locked) secrets.remove(OLD)
        } else {
            secrets.set(names.first(), list)
            names.drop(1).forEach(secrets::remove)
        }
    }

    /**
     * Writes what [make] makes of the list as it is now, and whether that is there after a restart. When it is not (a full disk, a Keystore error) the list before is back:
     * an account that is only gone in memory would be signed in again at the next start. Waits for the disk: not on the main thread.
     */
    @Synchronized fun change(make: (String?) -> String?): Boolean {
        val before = try { read() } catch (_: SecretException) { return false }
        val kept = try { write(make(before)); flush() } catch (_: SecretException) { false }
        if (!kept) try { write(before) } catch (_: SecretException) { }
        return kept
    }

    /** The accounts of every waiting entry that can be read; from here on those entries are this run's. */
    private fun waiting(): String? {
        val found = WAITING.mapNotNull { name -> value(name)?.let { name to it } }
        own = found.map { it.first }.ifEmpty { listOfNotNull(WAITING.firstOrNull(::free)) }
        return found.map { it.second }.reduceOrNull(::join)
    }

    private fun free(name: String): Boolean = try { secrets.get(name) == null } catch (_: SecretException) { false }

    /** The accounts of [newer] added to [list], its active one last, so that one is in use. */
    private fun join(list: String, newer: String): String {
        val sessions = ArrayDeque<String>()
        var rest = newer
        while (rest.isNotEmpty()) {
            val id = KernRules.bundleActiveId(rest)
            if (id.isEmpty()) break
            sessions.addFirst(KernRules.bundleActive(rest))
            rest = KernRules.bundleRemoved(rest, id)
        }
        return sessions.fold(list) { all, session -> KernRules.bundleRecord(session, all) }
    }

    private fun value(name: String): String? = try { secrets.get(name) } catch (_: SecretException) { null }

    private companion object {
        const val LIST = "kontenGesamt"
        val WAITING = listOf("kontenGesamt.neu", "kontenGesamt.neu.2", "kontenGesamt.neu.3", "kontenGesamt.neu.4")
        const val OLD = "konten"
    }
}
