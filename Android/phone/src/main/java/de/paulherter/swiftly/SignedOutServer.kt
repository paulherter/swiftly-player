package de.paulherter.swiftly

import de.paulherter.swiftly.rustcore.host.AndroidSecretStore
import de.paulherter.swiftly.rustcore.host.StringPrefs
import de.paulherter.swiftly.rustcore.seerrHomeMemoryKey
import de.paulherter.swiftly.rustcore.seerrPasswordSlot
import de.paulherter.swiftly.rustcore.seerrSessionSlot
import de.paulherter.swiftly.rustcore.seerrSessionTimeSlot
import org.json.JSONArray
import org.json.JSONObject

/** One signed-in account: its id in the list, and what the entries of the device name it by. */
internal class ListedAccount(val id: String, val userId: String, val userName: String, val address: String, val token: String,
    /** Stored as an account of a Swiftly Engine. */
    val engine: Boolean = false) {
    /** The per-server entries name the server in lower case without a trailing slash. */
    val server: String get() = address.lowercase().trimEnd('/')
}

/** The accounts of a stored list. */
internal fun listedAccounts(bundle: String?): List<ListedAccount> {
    val cards = runCatching { JSONArray(KernRules.bundleOverview(bundle.orEmpty())) }.getOrNull() ?: return emptyList()
    val ids = (0 until cards.length()).flatMap { i ->
        val accounts = cards.getJSONObject(i).getJSONArray("konten")
        (0 until accounts.length()).map { accounts.getJSONObject(it).getString("kennung") }
    }
    return ids.mapNotNull { id ->
        val o = runCatching { JSONObject(KernRules.bundleActive(KernRules.bundleSwitch(bundle.orEmpty(), id))) }.getOrNull() ?: return@mapNotNull null
        ListedAccount(id, o.optString("userID"), o.optString("userName"), o.optString("serverURL"), o.optString("accessToken"), o.optString("kind") == "swiftly")
    }
}

/**
 * Whether a refused account waits for its new sign-in at [server] ([rows]: "sign in again"): that sign-in still needs the server's own
 * headers. A row that does not name its server may be this one (the core's rule, `server_is_unused`).
 */
internal fun waitsForSignIn(server: String, rows: List<SignInAgainRow>): Boolean =
    rows.any { row -> row.address?.let { it.lowercase().trimEnd('/') == server } ?: true }

/**
 * What a sign-out deletes on this device: always the account's own Seerr session, and with the last account of a server everything that
 * opens or shows this server: its own headers, the Seerr sessions, the Seerr address and mode and the music server of every profile that was here.
 * A refused account is no sign-out: what it has at Seerr waits with it for the new sign-in, however that one is done.
 * Nothing of it is a change of the user's for the settings sync: Seerr stays connected on the other devices.
 */
internal class SignedOutServer(
    private val app: StringPrefs, private val core: StringPrefs, private val secrets: AndroidSecretStore,
    /** Takes the own headers of an address out of the core's table and the vault. */
    private val headersOff: (address: String) -> Unit,
) {
    /**
     * [left] was signed out; [before] and [now] are the lists before and after (`null` for [before]: it could not be read whole, so nobody
     * knows who else is at the server). [keepHeaders]: this or another account waits for a new sign-in there, which needs them.
     * [refused]: [left] is the one that waits, its own Seerr entries stay. [waiting]: it or another one waits there, everybody's stay.
     * Returns whether [left] was the last one at its server.
     */
    fun forget(left: ListedAccount, before: String?, now: String?, keepHeaders: Boolean, refused: Boolean = false, waiting: Boolean = refused): Boolean {
        val rest = listedAccounts(now)
        // Signed in again while the server was told.
        if (rest.any { it.id == left.id }) return false
        val server = left.server
        if (!refused) {
            secrets.erase(seerrSessionSlot(server, left.userName))
            app.remove(seerrSessionTimeSlot(server, left.userName))
            app.remove(seerrOwnAccountSlot(server, left.userName))
            core.remove("seerrMoveRefused|$server|" + left.userName.trim().lowercase())
        }
        if (server.isEmpty() || before == null || (listedAccounts(before) + rest).any { it.id != left.id && it.server == server }) return false

        // The session from before profiles were told apart names nobody: whoever comes next would take it.
        if (waiting) secrets.erase("seerr|$server") else seerrOff(server)
        app.remove("seerrHome-" + seerrHomeMemoryKey(server))
        app.remove(seerrEngineMark(server))
        if (!keepHeaders) headersOff(left.address)
        return true
    }

    /** Where Seerr and the music server are and how Seerr is looked for, also as put aside for a profile (the core's `forget_seerr`). */
    private val placeOfSeerr = listOf("seerrServer", "seerrModus", "droppedneedleServer")

    private fun seerrOff(server: String) {
        (secrets.names("seerr|$server|") + "seerr|$server").forEach(secrets::erase)
        app.keys().filter { key ->
            key.startsWith("seerrSyncZeit|$server|") || key.startsWith("seerrOwnAccount|$server|") || (placeOfSeerr.any(key::startsWith) && (key.endsWith("|$server") || "|$server|" in key))
        }.forEach(app::remove)
        core.keys().filter { it.startsWith("seerrMoveRefused|$server|") }.forEach(core::remove)
        noteSeerrGone(server)
    }

    /**
     * The server's copy of the settings still has all of that, with the time its profiles know already. The minus sign tells
     * the settings sync to take that copy after a new sign-in all the same (the core's names and rule: `keys`, `forget_seerr`).
     */
    private fun noteSeerrGone(server: String) {
        val front = listOf("einstellungenSyncVorKonto", "einstellungenSyncStandVon", "einstellungenSyncKonto")
            .firstNotNullOfOrNull { app.get(it)?.takeIf(String::isNotEmpty) }
        for (key in app.keys()) {
            val who = if (key == "einstellungenSyncServer") front else key.substringAfter("einstellungenSyncServerParked|", "")
            // `<user>|<address>`, as the settings sync names its profiles.
            if (who.isNullOrEmpty() || who.substringAfter('|').lowercase().trimEnd('/') != server) continue
            app.get(key)?.takeIf { (it.toDoubleOrNull() ?: 0.0) > 0 }?.let { app.put(key, "-$it") }
        }
    }

    /**
     * A row "sign in again" for [address] is gone ([rows]: those left, [now]: the accounts signed in). Whoever waited there and did not
     * come back (another person signed in instead, or nobody) leaves nothing: no Seerr session, no password, and with nobody left at the
     * server its own headers go as well.
     */
    fun waitedInVain(address: String, now: String?, rows: List<SignInAgainRow>) {
        val server = address.lowercase().trimEnd('/')
        if (server.isEmpty() || waitsForSignIn(server, rows)) return
        val here = listedAccounts(now).filter { it.server == server }
        if (here.isEmpty()) { seerrOff(server); app.remove("seerrHome-" + seerrHomeMemoryKey(server)); app.remove(seerrEngineMark(server)); headersOff(address); return }
        val kept = here.flatMap { listOf(seerrSessionSlot(server, it.userName), seerrPasswordSlot(server, it.userName)) }.toSet()
        secrets.names("seerr|$server|").filterNot(kept::contains).forEach(secrets::erase)
        val times = here.map { seerrSessionTimeSlot(server, it.userName) }.toSet()
        app.keys().filter { it.startsWith("seerrSyncZeit|$server|") && it !in times }.forEach(app::remove)
        val own = here.map { seerrOwnAccountSlot(server, it.userName) }.toSet()
        app.keys().filter { it.startsWith("seerrOwnAccount|$server|") && it !in own }.forEach(app::remove)
        val marks = here.map { "seerrMoveRefused|$server|" + it.userName.trim().lowercase() }.toSet()
        core.keys().filter { it.startsWith("seerrMoveRefused|$server|") && it !in marks }.forEach(core::remove)
    }
}
