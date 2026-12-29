package de.paulherter.swiftly

import androidx.compose.runtime.mutableStateOf
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import de.paulherter.swiftly.rustcore.ProfileSyncRan
import de.paulherter.swiftly.rustcore.ProfileSyncSeerr
import de.paulherter.swiftly.rustcore.SyncEventInfo
import de.paulherter.swiftly.rustcore.SyncFailInfo
import de.paulherter.swiftly.rustcore.SyncKind
import de.paulherter.swiftly.rustcore.settingsSyncEntries
import de.paulherter.swiftly.rustcore.host.AndroidSettingsStore
import de.paulherter.swiftly.rustcore.profileSyncScope
import de.paulherter.swiftly.rustcore.profileSyncStamp
import de.paulherter.swiftly.rustcore.seerrSessionSlot
import de.paulherter.swiftly.rustcore.seerrSessionTimeSlot
import de.paulherter.swiftly.rustcore.SlotAccount
import de.paulherter.swiftly.rustcore.settingsSyncInheritGroups
import de.paulherter.swiftly.rustcore.settingsSyncInheritPlan
import de.paulherter.swiftly.rustcore.settingsSyncSlotKeys
import org.json.JSONArray
import org.json.JSONObject
import org.json.JSONTokener

/**
 * The change time (ms) of a Seerr session the app gave up or moved to https by itself: below zero, which the core never writes
 * to the server (`SettingsSync::seerr_step`). `null` without a time.
 */
internal fun ownDoing(time: String?): String? =
    time?.toDoubleOrNull()?.toLong()?.takeIf { it != 0L }?.let { (-kotlin.math.abs(it)).toString() }

/** The signed-in accounts of [bundle], named as the profile slots name them (`<user>|<address>`, `|` and `Settings.serverKey`). */
internal fun slotAccounts(bundle: String): List<SlotAccount> {
    val cards = runCatching { JSONArray(KernRules.bundleOverview(bundle)) }.getOrNull() ?: return emptyList()
    val ids = (0 until cards.length()).flatMap { i ->
        val accounts = cards.getJSONObject(i).getJSONArray("konten")
        (0 until accounts.length()).map { accounts.getJSONObject(it).getString("kennung") }
    }
    return ids.mapNotNull { id ->
        val session = runCatching { JSONObject(KernRules.bundleActive(KernRules.bundleSwitch(bundle, id))) }.getOrNull()
        val address = session?.optString("serverURL").orEmpty()
        val user = session?.optString("userID").orEmpty()
        if (user.isEmpty() || address.isEmpty()) null
        else SlotAccount(user + "|" + address, "|" + address.lowercase().trimEnd('/'))
    }
}

/**
 * **Keeps the synced settings equal across devices** through the Jellyfin account's display preferences. The rules (keys,
 * encoding, who wins, whose times and values these are) are the core's (`StoreSync`); this class only watches the device, says
 * whose change it was and starts the runs.
 *
 * **A run belongs to a profile, not to whoever is in front.** The profile whose values the settings hold ([front]) can be another
 * one than the account the app already calls current: a sign-out waits for the server, a new account for its motion. A change
 * is always the front's, and the one that is left gets its own run (F-405, F-408).
 *
 * Starts on every account change (launch, sign-in, switch) and when the app comes to the front,
 * never in the way; a failure (offline, old server, no right) is forgotten. After a change it waits
 * two seconds, then fetches, compares and writes.
 */
class SettingsSyncRun(private val app: SwiftlyApplication, private val run: CoroutineScope) {
    private companion object {
        const val ON = "einstellungenSync"
        const val ACCOUNT = "einstellungenSyncKonto"
        const val REMOTE = "einstellungenSyncServer"
        const val SYNCED = "einstellungenSyncAbgeglichen"
        const val SET_BY = "einstellungenSyncVorKonto"
        const val BOOK = "einstellungenSyncStandVon"
        const val SEERR_SERVER = "seerrServer"
        const val SEERR_MODE = "seerrModus"
        const val RETRY_FIRST_MS = 60_000L
        const val RETRY_LAST_MS = 3_600_000L
        /** The synced settings come from the core (names, per-server, encoding): no list of our own. */
        val entries by lazy { settingsSyncEntries() }
        val names by lazy { entries.mapTo(HashSet()) { it.name } }
    }

    /** A profile and what a run needs to speak for it, also when it is no longer in front. [session] carries the token: never logged. */
    private class Profile(val key: String, val server: String, val user: String, val session: String) {
        /** What the names of its per-server settings end in. */
        val suffix get() = "|$server"
    }

    private val store get() = app.store

    /** The settings for the core's own moves and runs: what they write is no change of the user's. */
    private fun quietStore() = AndroidSettingsStore(store.plain)

    /** The switch in the settings. **On by default.** */
    val on = mutableStateOf(store.rememberValue(ON) != "0")
    fun onSet(value: Boolean) {
        on.value = value
        store.remember(ON, if (value) "1" else "0")
        report(if (value) SyncEventInfo.SwitchOn(nowSeconds()) else SyncEventInfo.SwitchOff)
        if (value) request(null)
    }

    /** The profile whose values the settings hold; `null` while nobody is signed in. */
    @Volatile private var front: Profile? = null
    /** Profiles that were left with a change still waiting, by key. */
    private val left = LinkedHashMap<String, Profile>()
    private var waiting: Job? = null
    private var seerrRetry: Job? = null
    private var seerrRetryMs = RETRY_FIRST_MS
    private var running = false
    private var again = false
    private var applying = false
    private var lastRun = 0L
    private var snapshot: Map<String, String> = emptyMap()

    /** Once, after the store exists. A change to a synced key stamps the time and schedules a run. */
    fun attach() {
        snapshot = values()
        store.onChange = { key ->
            if (!applying && names.contains(key.substringBefore('|'))) changed()
        }
        app.seerrChanged = { seerrChanged() }
    }

    private fun seerrChanged() {
        // When the Seerr connection last changed here, per server and user; see `SettingsSync.seerrStep`.
        // Never earlier than the change this device knows of already: with the clock of another device ahead of this one, a sign-in made
        // here just now would otherwise lose against the older session from there (F-620, the core's `change_seerr`).
        val slot = seerrSessionTimeSlot(app.seerrServer(), app.seerrUserName().orEmpty())
        val known = store.rememberValue(slot)?.toDoubleOrNull()?.let { kotlin.math.abs(it).toLong() } ?: 0
        store.remember(slot, maxOf(System.currentTimeMillis(), known + 1).toString())
        if (on.value) request(1000)
    }

    /**
     * Whether the profile in front still awaits its server's Seerr settings: no run has met them yet (no time, or zero next to a profile
     * that has met its own), or a sign-out took them (the core's minus sign).
     */
    fun awaitsSeerrSettings(): Boolean = isFront(app.accountId()) && (store.rememberValue(REMOTE)?.toDoubleOrNull() ?: 0.0) <= 0

    /** After an account switch the per-server entry has another device key; that is no change by the user. */
    fun rebind() { snapshot = values(); report(SyncEventInfo.AccountSwitched(on.value, lastSeconds())) }

    /** The one sync state lives in the core (`syncEvent`); this class only reports what happened (the line under the switch reads it). */
    private fun report(event: SyncEventInfo) { runCatching { app.rk.core().syncEvent(event) } }

    private fun nowSeconds(): Double = System.currentTimeMillis() / 1000.0

    private fun lastSeconds(): Double? = store.rememberValue(SYNCED)?.toDoubleOrNull()?.let { it / 1000.0 }

    private fun changed() {
        val now = values()
        if (now == snapshot) return
        snapshot = now
        profileSyncStamp(quietStore(), front?.key ?: return, nowSeconds())
        if (on.value) request(2000)
    }

    // MARK: Reading the device

    private fun values(): Map<String, String> {
        val out = linkedMapOf<String, String>()
        for (e in entries) {
            val key = if (e.perServer) e.name + "|" + front?.server.orEmpty() else e.name
            val raw = store.rememberValue(key) ?: continue
            when (e.kind) {
                SyncKind.BOOL -> raw.takeIf { it == "1" || it == "0" }?.let { out[e.name] = (it == "1").toString() }
                SyncKind.INT -> raw.toIntOrNull()?.takeIf { it in 0..3600 }?.let { out[e.name] = it.toString() }
                SyncKind.TEXT -> out[e.name] = raw
                SyncKind.LIST -> raw.takeIf { runCatching { JSONArray(it) }.isSuccess }?.let { out[e.name] = it }
                SyncKind.JSON -> raw.takeIf { runCatching { JSONTokener(it).nextValue() }.getOrNull().let { v -> v is JSONObject || v is JSONArray } }
                    ?.let { out[e.name] = it }
            }
        }
        return out
    }

    // MARK: Whose settings these are

    /**
     * The first start after an update from 1.1.0 or older: every signed-in profile keeps what applied to the whole device until
     * then (F-395). Once per group; a value a profile holds already stays, and a profile added later inherits nothing.
     */
    private fun inheritProfileSlots(active: String) {
        for (group in settingsSyncInheritGroups(active, slotAccounts(app.store.accounts.orEmpty()))) {
            val keys = settingsSyncSlotKeys(group.suffix, active)
            if (store.rememberValue(keys.kept) != null) continue
            val plan = settingsSyncInheritPlan(group.suffix, store.rememberValue(keys.owner), group.accounts)
            for (c in plan.copies) if (store.rememberValue(c.to) == null) store.rememberValue(c.from)?.let { store.rememberQuietly(c.to, it) }
            plan.owner?.let { store.rememberQuietly(keys.owner, it) }
            plan.marks.forEach { store.rememberQuietly(it, "1") }
        }
    }

    /**
     * Up to 1.1.1.1 one change time served all profiles and [ACCOUNT] only said who synced last. When that is not the one whose
     * values are here, the time may be the change of either. It goes to the one whose values are here, who then takes the
     * server's copy first: nothing old is written over anything newer. The usual case, the same profile, keeps its change.
     */
    private fun adoptOldTimes() {
        if (store.rememberValue(BOOK) != null || store.rememberValue(SET_BY) != null) return
        val synced = store.rememberValue(ACCOUNT).orEmpty()
        val holder = store.rememberValue(settingsSyncSlotKeys("", "").owner).orEmpty()
        if (synced.isNotEmpty() && holder.isNotEmpty() && synced != holder) store.rememberQuietly(SET_BY, holder)
    }

    /**
     * Makes the settings the ones of the current account: the core parks those of the profile before, with its times. Before
     * anything reads or writes a setting of the account. A change of the profile before that still waits is sent now.
     */
    fun scopeProfileSlots() {
        val before = front
        val session = store.accounts?.let { KernRules.bundleActive(it) }?.let { runCatching { JSONObject(it) }.getOrNull() }
        if (app.accountId().isEmpty() || session == null) { front = null; return }
        val next = Profile(app.accountId() + "|" + app.activeServer().orEmpty(), app.settings.serverKey(), app.seerrUserName().orEmpty(), session.toString())
        inheritProfileSlots(next.key)
        val moves = store.rememberValue(settingsSyncSlotKeys("", next.key).owner) != next.key ||
            store.rememberValue(settingsSyncSlotKeys(next.suffix, next.key).owner) != next.key
        adoptOldTimes()
        profileSyncScope(quietStore(), next.suffix, next.key)
        front = next
        left.remove(next.key)
        // The switches the core holds itself (hollow series, delete lock) are this profile's from now on too.
        if (moves) { app.settings.reloadAll(); app.settings.coreSwitchesTell(); snapshot = values() }
        if (before != null && before.key != next.key && (waiting != null || again)) {
            left[before.key] = before
            request(null)
        }
    }

    /** Whether the settings hold this account's values already (they follow a switch a moment after the account did). */
    fun isFront(accountId: String): Boolean = front?.key?.substringBefore('|') == accountId

    // MARK: Talking to the server

    fun request(delayMs: Long?) {
        if (!on.value || front == null) return
        waiting?.cancel()
        waiting = run.launch {
            if (delayMs != null) delay(delayMs)
            drain()
        }
    }

    /** One run at a time; a request that arrives during a run asks for one more. */
    private suspend fun drain() {
        waiting = null
        if (running) { again = true; return }
        running = true
        try {
            do {
                again = false
                if (!on.value) break
                val who = left.values.toList().also { left.clear() } + listOfNotNull(front)
                // A bad answer must not stop syncing for the rest of the process.
                for (one in who) try { runOnce(one) } catch (e: kotlinx.coroutines.CancellationException) { throw e } catch (_: Exception) {}
            } while (again)
        } finally {
            running = false
        }
    }

    /** Whether [who] is still signed in here: a run that was under way at the sign-out must not bring anything of it back. */
    private fun signedIn(who: Profile): Boolean {
        val user = runCatching { JSONObject(who.session).optString("userID") }.getOrNull()
        return listedAccounts(store.accounts).any { it.userId == user && it.server == who.server }
    }

    private suspend fun runOnce(who: Profile) {
        lastRun = System.currentTimeMillis()
        // The access is only in the vault: it goes into the run and comes back from it, never through the settings or the log.
        val slot = if (who.key == app.accountId() + "|" + app.activeServer().orEmpty()) app.seerrKey() else seerrSessionSlot(who.server, who.user)
        val timeKey = seerrSessionTimeSlot(who.server, who.user)
        val timeBefore = store.rememberValue(timeKey)
        val round = runCatching {
            app.rk.profileSyncRun(who.session, quietStore(), who.suffix, who.key,
                ProfileSyncSeerr(store.vaultRead(slot), timeBefore?.toDoubleOrNull()?.takeIf { it != 0.0 }), nowSeconds())
        }.getOrElse { if (it is kotlinx.coroutines.CancellationException) throw it; null }
        val isFront = front?.key == who.key
        // The settings first: until the app has read them, a change of the user's would write the old ones over the server's.
        when (round?.ran) {
            ProfileSyncRan.APPLIED -> {
                if (isFront) taken()
                AppLog.writeOut("[Abgleich] Einstellungen vom Server übernommen")
                if (isFront) report(SyncEventInfo.Pulled(nowSeconds(), false))
            }
            ProfileSyncRan.PUSHED -> {
                AppLog.writeOut("[Abgleich] Einstellungen zum Server geschrieben")
                if (isFront) report(SyncEventInfo.Pushed(nowSeconds()))
            }
            ProfileSyncRan.NOTHING, ProfileSyncRan.READ_ONLY, ProfileSyncRan.NO_CAPABILITY -> if (isFront) report(SyncEventInfo.Agreed(nowSeconds()))
            ProfileSyncRan.OFF -> {}
            ProfileSyncRan.UNREACHABLE, null -> {
                AppLog.writeOut("[Abgleich] übersprungen")
                if (isFront) report(SyncEventInfo.Failed(nowSeconds(), SyncFailInfo.NET))
            }
        }
        round?.seerr?.let { takeSeerr(it, who, slot, timeKey, timeBefore) }
    }

    /** Takes the Seerr session a run brought. One on http next to a media server on https only together with Seerr's address. */
    private suspend fun takeSeerr(kept: ProfileSyncSeerr, who: Profile, slot: String, timeKey: String, timeBefore: String?) {
        val open = kept.access?.let { SeerrHttpsMove.openNextToHttps(it, who.server) } == true
        val place = if (open && front?.key == who.key) placeOfSeerr(who) else null
        val isFront = front?.key == who.key
        if (!signedIn(who)) return
        // Connected or disconnected here while the answers were on their way: that stays, and the next run sends it.
        if (store.rememberValue(timeKey) != timeBefore) { again = true; return }
        // Without its address and mode nobody can tell whether the session has to move to https first. Nothing of it is noted, so every
        // later run brings it again: the one asked for here, the next start's, or the one when a profile that was left is back.
        if (open && (place == null || !isFront)) return retrySeerr(who)
        if (open) seerrRetryMs = RETRY_FIRST_MS
        place?.let { keepPlace(it, who) }
        // Disconnected on another device: nothing signs in by itself any more, and the next sign-in is no longer the one with an own
        // Seerr account (as `SeerrModel.adopt`).
        if (kept.access.isNullOrEmpty()) {
            store.forget(seerrOwnAccountSlot(who.server, who.user))
            VaultSeerrPassword(store, who.server, who.user).forget()
        }
        // A device up to 1.1.1 sent its session along: whose the one before was says nothing about that one, and Seerr's next answer
        // notes it anew. Where Seerr cannot say it (Plex, a Swiftly Engine) the note stays, or the media server account would sign in
        // by itself again.
        val theirs = SeerrScreens.connectionOf(kept.access.orEmpty())?.cookie.orEmpty()
        val another = theirs.isNotEmpty() && theirs != store.vaultRead(slot)?.let { SeerrScreens.connectionOf(it) }?.cookie &&
            app.seerrMediaUser(who.session, who.server) != null
        app.seerrAdopt(kept.access.orEmpty(), slot) {
            if (another) store.forget(seerrOwnAccountSlot(who.server, who.user))
            kept.changedMs?.let { store.remember(timeKey, it.toLong().toString()) }
        }
    }

    /** One more run in a while, each time later. Not a change that waits ([waiting]): it ends with the profile being left or signed out. */
    private fun retrySeerr(who: Profile) {
        if (front?.key != who.key) return
        seerrRetry?.cancel()
        val after = seerrRetryMs
        seerrRetryMs = (after * 2).coerceAtMost(RETRY_LAST_MS)
        seerrRetry = run.launch {
            delay(after)
            if (front?.key == who.key) request(null)
        }
    }

    /**
     * Where the profile's Seerr is and how it is looked for, as the server's copy says. A run leaves the address out (the core keeps
     * `seerrServer` to this device), and all of its values when a setting changed here meanwhile. `null`: no answer.
     */
    private suspend fun placeOfSeerr(who: Profile): Map<String, String>? = runCatching { app.rk.profileSyncRead(who.session) }
        .getOrElse { if (it is kotlinx.coroutines.CancellationException) throw it; null }

    /** Keeps [place] of the profile in front before the session comes; what this device holds itself stays. No change of the user's. */
    private fun keepPlace(place: Map<String, String>, who: Profile) {
        for (name in listOf(SEERR_SERVER, SEERR_MODE)) {
            val key = name + who.suffix
            if (store.rememberValue(key) == null) place[name]?.let { store.rememberQuietly(key, it) }
        }
        snapshot = values()
    }

    /** The core wrote the server's values into the store: the app reads them again. None of that is a change of the user's. */
    private fun taken() {
        applying = true
        try {
            app.settings.reloadAll()
            app.settings.subtitleLook.takeIf { it.isNotEmpty() }?.let { raw ->
                val clean = KernRules.subtitleLookNormalise(raw)
                if (clean != raw) app.settings.subtitleLook = clean
            }
            app.settings.coreSwitchesTell()
        } finally { applying = false }
        snapshot = values()
        app.hiddenChannelsTaken()
    }

    /** App to the front: at most once a minute. */
    fun toFront() {
        if (System.currentTimeMillis() - lastRun > 60_000) request(null)
    }
}
