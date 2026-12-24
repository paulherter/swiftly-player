package de.paulherter.swiftly

import android.content.SharedPreferences
import de.paulherter.swiftly.rustcore.LiveChannelsEffect
import de.paulherter.swiftly.rustcore.LiveChannelsIntent
import de.paulherter.swiftly.rustcore.LiveChannelsVm
import org.json.JSONArray

/**
 * The Live TV channels a profile hid, under the synced key of the core (`liveVersteckt|<server>`), so they follow the profile to its
 * other devices (F-409). Up to 1.1.1.1 the list lay in a file of the Live TV pages that never left the device: [old] is that
 * file and [oldKey] its entry, taken over once and without a change time. A list from another device goes before it.
 *
 * The stored list is the one of the profile in front, and a Live TV page can still take a press after a switch: the list
 * belongs to the profile it was made for, and only while that one is in front it is written or taken over (F-405).
 */
internal class HiddenChannels(private val app: SwiftlyApplication, private val old: SharedPreferences, private val oldKey: String) {
    private val store = app.store
    private val key = "liveVersteckt|" + app.settings.serverKey()
    private val owner = app.accountId()
    val ownerInFront: Boolean get() = app.settingsSync.isFront(owner)

    fun read(): List<String> {
        store.rememberValue(key)?.let { raw ->
            return runCatching { JSONArray(raw).let { j -> (0 until j.length()).map { j.getString(it) } } }.getOrDefault(emptyList())
        }
        val before = old.getString(oldKey, "").orEmpty().split("\n").filter { it.isNotEmpty() }
        if (before.isNotEmpty()) store.rememberQuietly(key, JSONArray(before).toString())
        return before
    }

    /** What the page's own model was told last. */
    private var known = read().toSet()

    /**
     * The list came from another device while the page was already built: hides and shows in [channels] what differs. What the
     * model asks to store for that is not stored, the list is in the settings already.
     */
    fun taken(channels: LiveChannelsVm): List<LiveChannelsEffect> {
        val changes = changes()
        if (changes.isEmpty()) return emptyList()
        for ((id, hidden) in changes) channels.send(LiveChannelsIntent.Hide(id, hidden))
        return channels.takeEffects().filter { it !is LiveChannelsEffect.SaveHidden }
    }

    /** The channels that are hidden (`true`) or shown again (`false`) since the page's model heard of them. */
    fun changes(): Map<String, Boolean> {
        if (!ownerInFront) return emptyMap()
        val want = read().toSet()
        val out = (want - known).associateWith { true } + (known - want).associateWith { false }
        known = want
        return out
    }

    /** A change of the user's: the sync sends it. */
    fun save(ids: List<String>) {
        if (!ownerInFront) return
        known = ids.toSet()
        val raw = JSONArray(ids).toString()
        if (raw != store.rememberValue(key)) store.remember(key, raw)
    }
}
