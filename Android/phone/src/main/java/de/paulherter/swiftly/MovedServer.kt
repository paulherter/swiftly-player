package de.paulherter.swiftly

import de.paulherter.swiftly.rustcore.AccountRef
import de.paulherter.swiftly.rustcore.PlexRouteInfo
import de.paulherter.swiftly.rustcore.host.StringPrefs
import de.paulherter.swiftly.rustcore.seerrHomeMemoryKey
import de.paulherter.swiftly.rustcore.seerrPasswordSlot
import de.paulherter.swiftly.rustcore.seerrSessionSlot
import de.paulherter.swiftly.rustcore.seerrSessionTimeSlot
import de.paulherter.swiftly.rustcore.settingsSyncProfileSlots
import org.json.JSONArray
import org.json.JSONObject

/**
 * The stored [session] of the [current] account at the [route] found for [searched]; `null`: the search was for another account
 * (two profiles of one server have the same address), so nothing of it may be kept in this session.
 */
internal fun sessionAt(route: PlexRouteInfo, searched: AccountRef, current: AccountRef?, session: String?): String? {
    if (current != searched) return null
    val o = runCatching { JSONObject(session.orEmpty()) }.getOrNull() ?: return null
    o.put("serverURL", route.uri).put("accessToken", route.token)
    o.optJSONObject("plex")?.put("isLocal", route.isLocal)?.put("isRelay", route.isRelay)
    return o.toString()
}

/** An account whose server got another address (a Plex server), and whether other accounts sit at the two addresses. */
data class MovedAccount(
    val userId: String, val userName: String,
    /** As stored in the account, not lower-cased. */
    val from: String, val to: String,
    val othersAtFrom: Boolean, val othersAtTo: Boolean,
)

/** The per-server entries name the server in lower case without a trailing slash (`Settings.serverKey`, `seerrServer`). */
private fun serverForm(address: String) = address.lowercase().trimEnd('/')

/** What moves for the account [id] of [bundle] (the accounts before the move) when [session] is its new session; `null`: nothing. */
fun movedAccount(bundle: String, id: String, session: String): MovedAccount? {
    fun addressOf(account: String) = runCatching {
        JSONObject(KernRules.bundleActive(KernRules.bundleSwitch(bundle, account))).optString("serverURL")
    }.getOrNull().orEmpty()
    val cards = runCatching { JSONArray(KernRules.bundleOverview(bundle)) }.getOrNull() ?: return null
    val ids = (0 until cards.length()).flatMap { i ->
        val accounts = cards.getJSONObject(i).getJSONArray("konten")
        (0 until accounts.length()).map { accounts.getJSONObject(it).getString("kennung") }
    }
    if (id !in ids) return null
    val new = runCatching { JSONObject(session) }.getOrNull() ?: return null
    val from = addressOf(id)
    val to = new.optString("serverURL")
    if (from.isEmpty() || to.isEmpty() || serverForm(from) == serverForm(to)) return null
    val others = ids.filter { it != id }.map { serverForm(addressOf(it)) }
    return MovedAccount(new.optString("userID"), new.optString("userName"), from, to, serverForm(from) in others, serverForm(to) in others)
}

/**
 * Takes everything stored under the old address along to the new one; the names of the entries stay as they are. Copies now
 * and returns what deletes the old entries, to be called once the accounts hold the new address.
 *
 * - The account's own (Seerr session, password, their times and the note of a refused move, the last Live TV answer) replaces
 *   whatever is there under the new address.
 * - The profile's (`settingsSyncProfileSlots`: where Seerr is, its mode, the libraries, ...) goes along when this profile holds
 *   the server's entries now. When another profile holds them at the new address, it is parked for this one, as at a profile
 *   switch. The owner's name stays at the old address while another account is there: its switch needs to know whose entries
 *   were in use, or its own parked ones are not brought back.
 * - Everything else kept per server stays behind as well while another account still uses the old address, and does
 *   not replace what an account at the new address has.
 *
 * Not moved: the own headers. They are credentials for the host they were entered for. Caches are filled again.
 */
fun moveServerKeys(
    account: MovedAccount, app: StringPrefs, core: StringPrefs,
    vaultRead: (String) -> String?, vaultWrite: (String, String?) -> Unit,
): () -> Unit {
    val old = serverForm(account.from)
    val new = serverForm(account.to)
    val ownerOld = account.userId + "|" + account.from
    val ownerNew = account.userId + "|" + account.to
    val clear = mutableListOf<() -> Unit>()

    fun StringPrefs.carry(from: String, to: String, keep: Boolean = false) {
        val value = get(from) ?: return
        put(to, if (value == ownerOld) ownerNew else value)
        if (!keep) clear += { remove(from) }
    }

    // The account's own. Nothing under the old name means nothing: an older entry under the new one goes. An old secret that
    // cannot be read right now reads as nothing too, so only one that was copied is deleted.
    for (slot in listOf(::seerrSessionSlot, ::seerrPasswordSlot)) {
        val from = slot(old, account.userName)
        val value = vaultRead(from)
        vaultWrite(slot(new, account.userName), value)
        if (value != null) clear += { vaultWrite(from, null) }
    }
    val time = seerrSessionTimeSlot(new, account.userName)
    app.remove(time)
    app.carry(seerrSessionTimeSlot(old, account.userName), time)
    app.remove(seerrOwnAccountSlot(new, account.userName))
    app.carry(seerrOwnAccountSlot(old, account.userName), seerrOwnAccountSlot(new, account.userName))
    // The core's names: `move_refused_slot`, `live_offer_scope`.
    val refused = { server: String -> "seerrMoveRefused|$server|" + account.userName.trim().lowercase() }
    core.remove(refused(new))
    core.carry(refused(old), refused(new))
    core.carry("liveTvOffered.${account.from}#${account.userId}", "liveTvOffered.${account.to}#${account.userId}")

    // The profile's and the server's.
    val holds = app.get("profileSlotsOwner|$old").let { it.isNullOrEmpty() || it == ownerOld }
    val taken = app.get("profileSlotsOwner|$new").let { !it.isNullOrEmpty() && it != ownerNew }
    val parked = settingsSyncProfileSlots("|$new", ownerNew, "-", kept = true, begun = true).moves.associate { it.from to it.to }
    // The parked ones first: what the profile holds now is newer than a leftover parked under the same name.
    for (key in app.keys().sortedBy { !it.endsWith("|$ownerOld") }) {
        if (key.contains(".tresor")) continue
        if (key.endsWith("|$ownerOld")) {
            // Parked for this profile: `<name>Parked|<server>|<owner>`, or without the server for the whole device.
            val name = key.removeSuffix("|$ownerOld")
            app.carry(key, (if (name.endsWith("|$old")) name.removeSuffix("|$old") + "|$new" else name) + "|$ownerNew")
        } else if (key.endsWith("|$old") && key.count { it == '|' } == 1) {
            val to = key.removeSuffix("|$old") + "|$new"
            val aside = parked[to]
            when {
                key == "profileSlotsOwner|$old" -> {
                    if (holds && taken && !account.othersAtFrom) clear += { app.remove(key) }
                    if (holds && !taken) app.carry(key, to, keep = account.othersAtFrom) // owner
                }
                aside != null -> { if (holds) app.carry(key, if (taken) aside else to) }
                account.othersAtTo && app.get(to) != null -> { if (!account.othersAtFrom) clear += { app.remove(key) } }
                else -> app.carry(key, to, keep = account.othersAtFrom)
            }
        } else if (runCatching { app.get(key) }.getOrNull() == ownerOld) {
            // The owner of the device-wide entries and the account of the last sync.
            clear += { app.put(key, ownerNew) }
        }
    }
    val shape = { server: String -> "seerrHome-" + seerrHomeMemoryKey(server) }
    app.carry(shape(old), shape(new), keep = account.othersAtFrom)
    return { clear.forEach { it() } }
}
