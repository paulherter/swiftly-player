package de.paulherter.swiftly

import org.json.JSONArray

/**
 * **When "Wer schaut?" opens, on every Android device.** Mirrors `ProfilePickerRule` (tvOS) and `AskAtLaunchRule` (iPhone, iPad).
 * The decision is made once per process, so a return from the background, a switch or a sign-in cannot bring it up. The picker's
 * own switch or button and the row in Profile > Konto read the same key; unset means on. The TV asks with a single account too;
 * the phone and the tablet ask from the second person on.
 */
object ProfilePickerRule {
    const val key = "askProfileAtLaunch"
    private const val minimum = 1
    private var decided: Boolean? = null

    fun asks(app: SwiftlyApplication): Boolean = app.store.rememberValue(key) != "0"
    fun set(app: SwiftlyApplication, on: Boolean) = app.store.remember(key, if (on) "1" else "0")

    /** All accounts of all servers, with the server's name. */
    fun accounts(app: SwiftlyApplication): List<Entry> {
        val bundle = app.store.accounts ?: return emptyList()
        val cards = runCatching { JSONArray(KernRules.bundleOverview(bundle)) }.getOrNull() ?: return emptyList()
        return (0 until cards.length()).flatMap { i ->
            val card = cards.getJSONObject(i)
            val list = card.optJSONArray("konten") ?: JSONArray()
            val address = card.optString("adresse")
            (0 until list.length()).map { list.getJSONObject(it) }.map { a ->
                Entry(a.optString("kennung"), a.optString("name"), a.optString("bild").ifEmpty { null },
                      serverName(app, address, card.optString("host")), a.optBoolean("aktiv"), address)
            }
        }
    }

    class Entry(val id: String, val name: String, val image: String?, val server: String, val active: Boolean,
                /** The server's address: the accounts of one server belong together. */
                val address: String)

    /** `Session` has no server name: what the server reported is kept per address, else the host. */
    private fun serverName(app: SwiftlyApplication, address: String, host: String): String =
        app.store.rememberValue("serverNamenCache|" + address.lowercase())?.takeIf { it.isNotEmpty() } ?: host

    fun remember(app: SwiftlyApplication, name: String?) {
        val address = app.activeServer() ?: return
        val host = runCatching { java.net.URI(address).host }.getOrNull()
        if (name.isNullOrEmpty() || name == host) return
        val k = "serverNamenCache|" + address.lowercase()
        if (app.store.rememberValue(k) != name) app.store.remember(k, name)
    }

    /** The TV. Evaluated on the first call in this process; later calls return the same answer. */
    fun opensAtLaunch(app: SwiftlyApplication, ready: Boolean): Boolean {
        decided?.let { return it }
        val now = ready && app.deepLink.value == null && accounts(app).size >= minimum && asks(app)
        decided = now
        return now
    }

    /** Phone and tablet (`AskAtLaunchRule.asks`), decided once per process as well. [always]: a test run opens it directly. */
    fun opensAtTouchLaunch(app: SwiftlyApplication, ready: Boolean, always: Boolean = false): Boolean {
        decided?.let { return it }
        val now = ready && (always || (asks(app) && people(accounts(app).map { it.name }) > 1))
        decided = now
        return now
    }

    /**
     * How many people the signed-in accounts are: the same name on two servers is one person, so one person with two servers is
     * never asked; servers are switched in the profile.
     */
    fun people(names: List<String>): Int = names.map { it.trim().lowercase() }.toSet().size

    /** Names that stand on more than one account: those get the server's name as a second line. */
    fun sharedNames(names: List<String>): Set<String> = names.groupingBy { it }.eachCount().filterValues { it > 1 }.keys

    /** The rows of the TV's picker: five pictures side by side, the rest below (tvOS `SwiftlySwitcher(.screen)`). */
    fun <T> rows(people: List<T>): List<List<T>> = people.chunked(5)

    /** Once a profile is chosen, a recreated activity in the same process must not ask again. */
    fun answered() { decided = false }
}
