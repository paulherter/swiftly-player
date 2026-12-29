package de.paulherter.swiftly

import de.paulherter.swiftly.rustcore.host.AndroidSecretStore
import de.paulherter.swiftly.rustcore.host.GcmSealer
import de.paulherter.swiftly.rustcore.host.StringPrefs
import de.paulherter.swiftly.rustcore.seerrPasswordSlot
import de.paulherter.swiftly.rustcore.seerrSessionSlot
import de.paulherter.swiftly.rustcore.seerrSessionTimeSlot
import javax.crypto.spec.SecretKeySpec
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** What a sign-out deletes on the device: the account's own, and everything of the server only with its last account. */
class SignedOutServerTest {
    private class Prefs : StringPrefs {
        val map = linkedMapOf<String, String>()
        override fun get(key: String) = map[key]
        override fun put(key: String, value: String) { map[key] = value }
        override fun remove(key: String) { map.remove(key) }
        override fun keys() = map.keys.toSet()
    }

    private val vault = Prefs()
    private val app = Prefs()
    private val core = Prefs()
    private val headersOff = mutableListOf<String>()
    private val secrets = AndroidSecretStore(vault, GcmSealer { SecretKeySpec(ByteArray(32) { 9 }, "AES") })

    private fun session(user: String, server: String) = JSONObject().put("accessToken", "t").put("userID", "id-$user").put("userName", user)
        .put("serverURL", server).put("kind", "jellyfin").toString()
    private fun list(vararg accounts: Pair<String, String>) = accounts.fold("") { all, (user, server) -> KernRules.bundleRecord(session(user, server), all) }

    private fun fill(): Set<String> {
        for (server in listOf(HERE, THERE)) for (user in listOf("Anna", "Ben")) {
            secrets.set(seerrSessionSlot(server, user), "x"); secrets.set(seerrPasswordSlot(server, user), "x")
            app.put(seerrSessionTimeSlot(server, user), "1"); app.put(seerrOwnAccountSlot(server, user), "true"); core.put("seerrMoveRefused|$server|" + user.lowercase(), "x")
        }
        for (server in listOf(HERE, THERE)) { app.put("seerrServer|$server", "x"); app.put("seerrServerParked|$server|id-Ben|$server", "x"); app.put("seerrModus|$server", "auto")
            app.put("seerrModusParked|$server|id-Ben|$server", "manual"); app.put("droppedneedleServer|$server", "x"); app.put("droppedneedleServerParked|$server|id-Ben|$server", "x") }
        return all()
    }
    private fun all() = vault.map.keys + app.map.keys + core.map.keys

    private fun forget(before: String?, now: String?, user: String = "Anna", refused: Boolean = false): Boolean {
        val left = listedAccounts(before ?: list("Anna" to HERE)).first { it.userName == user && it.server == HERE }
        return SignedOutServer(app, core, secrets) { headersOff += it }.forget(left, before, now, refused)
    }

    @Test fun theListNamesTheAccountsOfAnEngine() {
        val engine = JSONObject(session("Ben", THERE)).put("kind", "swiftly").toString()
        val all = KernRules.bundleRecord(engine, list("Anna" to HERE))
        assertEquals(mapOf(HERE to false, THERE to true), listedAccounts(all).associate { it.server to it.engine })
    }

    @Test fun theLastAccountTakesTheServerAlong() {
        val before = fill()
        assertTrue(forget(list("Anna" to HERE, "Ben" to THERE), list("Ben" to THERE)))
        assertEquals(listOf(HERE), headersOff)
        val left = all()
        assertEquals("of this server", emptySet<String>(), left.filterTo(mutableSetOf()) { HERE in it })
        assertEquals("the other server keeps all", before.filter { THERE in it }.toSet(), left.filter { THERE in it }.toSet())
    }

    /** Both sides have the same change time. Who lost the Seerr address with the sign-out is noted, so the sync brings it back. */
    @Test fun whoLostTheSeerrAddressIsNoted() {
        val times = listOf("einstellungenSyncServer", "einstellungenSyncServerParked|id-Ben|https://Here.example/",
            "einstellungenSyncServerParked|id-Ben|$THERE")
        app.put("einstellungenSyncStandVon", "id-Anna|$HERE")
        for (key in times) app.put(key, "5000.0")
        forget(list("Anna" to HERE, "Ben" to HERE), list("Ben" to HERE))
        assertEquals("the address is still here", listOf("5000.0", "5000.0", "5000.0"), times.map(app.map::get))
        // The second time at the server's answer.
        repeat(2) { forget(list("Anna" to HERE), null) }
        assertEquals(listOf("-5000.0", "-5000.0", "5000.0"), times.map(app.map::get))
    }

    @Test fun whileAnotherAccountIsThereOnlyTheOwnGoes() {
        val before = fill()
        assertFalse(forget(list("Anna" to HERE, "Ben" to HERE), list("Ben" to HERE)))
        assertEquals(emptyList<String>(), headersOff)
        assertEquals(setOf(seerrSessionSlot(HERE, "Anna") + ".tresor", seerrSessionTimeSlot(HERE, "Anna"), seerrOwnAccountSlot(HERE, "Anna"),
            "seerrMoveRefused|$HERE|anna"), before - all())
    }

    @Test fun aRefusedSignInKeepsTheHeadersForTheNextOne() {
        fill()
        assertTrue(forget(list("Anna" to HERE), null, refused = true))
        assertEquals(emptyList<String>(), headersOff)
        assertTrue(vault.map.keys.none { HERE in it })
    }

    /** Signed in by code there is no password, and one of Seerr's own is kept nowhere: only the session brings Seerr back. */
    @Test fun aRefusedAccountKeepsWhatItHasAtSeerr() {
        val before = fill()
        for (rest in listOf(null, list("Ben" to HERE))) {
            val all = if (rest == null) list("Anna" to HERE) else list("Anna" to HERE, "Ben" to HERE)
            val left = listedAccounts(all).first { it.userName == "Anna" }
            assertEquals(rest == null, SignedOutServer(app, core, secrets) { headersOff += it }.forget(left, all, rest, keepHeaders = true, refused = true))
            assertEquals(before, all())
        }
        assertEquals(emptyList<String>(), headersOff)
    }

    /** Ben signs out for good while Anna's sign-in ran out: his goes, hers waits. */
    @Test fun aSignOutLeavesTheOneWhoWaits() {
        val before = fill()
        val left = listedAccounts(list("Ben" to HERE)).single()
        assertTrue(SignedOutServer(app, core, secrets) { headersOff += it }.forget(left, list("Ben" to HERE), null, keepHeaders = true, waiting = true))
        assertEquals(setOf(seerrSessionSlot(HERE, "Ben") + ".tresor", seerrSessionTimeSlot(HERE, "Ben"), seerrOwnAccountSlot(HERE, "Ben"),
            "seerrMoveRefused|$HERE|ben"), before - all())
    }

    /** A session from before profiles were told apart would go to whoever comes next (`seerrKey`): not while somebody waits. */
    @Test fun nobodyInheritsWhatTheOneWhoWaitsHas() {
        fill(); secrets.set("seerr|$HERE", "x")
        val left = listedAccounts(list("Anna" to HERE)).single()
        SignedOutServer(app, core, secrets) { headersOff += it }.forget(left, list("Anna" to HERE), null, keepHeaders = true, refused = true)
        assertFalse("seerr|$HERE.tresor" in vault.map)
        assertTrue(seerrSessionSlot(HERE, "Anna") != seerrSessionSlot(HERE, "Ben") && seerrPasswordSlot(HERE, "Anna") != seerrPasswordSlot(HERE, "Ben"))
    }

    private fun waitedInVain(now: String?, vararg rows: SignInAgainRow) =
        SignedOutServer(app, core, secrets) { headersOff += it }.waitedInVain("$HERE/", now, rows.toList())

    @Test fun whoWaitedInVainLeavesNothing() {
        val before = fill()
        waitedInVain(list("Ben" to HERE), SignInAgainRow("jellyfin", HERE, "Anna", ""))
        assertEquals("the row is still there", before, all())
        waitedInVain(list("Ben" to HERE), SignInAgainRow("jellyfin", THERE, "Anna", ""))
        assertEquals(setOf(seerrSessionSlot(HERE, "Anna") + ".tresor", seerrPasswordSlot(HERE, "Anna") + ".tresor", seerrSessionTimeSlot(HERE, "Anna"),
            seerrOwnAccountSlot(HERE, "Anna"), "seerrMoveRefused|$HERE|anna"), before - all())
        assertEquals("Ben still needs them", emptyList<String>(), headersOff)
        waitedInVain(list("Ben" to THERE))
        assertEquals(listOf("$HERE/"), headersOff)
        assertEquals(emptySet<String>(), all().filterTo(mutableSetOf()) { HERE in it })
        assertEquals("the other server keeps all", before.filter { THERE in it }.toSet(), all().filter { THERE in it }.toSet())
    }

    @Test fun aRefusedAccountThatWaitsAtTheServerIsFound() {
        fun row(address: String?) = SignInAgainRow("jellyfin", address, "Ben", "")
        assertTrue(waitsForSignIn(HERE, listOf(row(THERE), row("https://Here.example/"))))
        assertTrue("a row without its server may be this one", waitsForSignIn(HERE, listOf(row(null))))
        assertFalse(waitsForSignIn(HERE, listOf(row(THERE))))
        assertFalse(waitsForSignIn(HERE, emptyList()))
    }

    @Test fun aListThatCannotBeReadLeavesTheServerAlone() {
        fill()
        assertFalse(forget(null, null))
        assertEquals(emptyList<String>(), headersOff)
        assertTrue(seerrSessionSlot(HERE, "Ben") + ".tresor" in vault.map)
    }

    @Test fun whoSignedInAgainMeanwhileKeepsEverything() {
        val before = fill()
        assertFalse(forget(list("Anna" to HERE), list("Anna" to HERE)))
        assertEquals(before, all())
    }

    private companion object {
        const val HERE = "https://here.example"
        const val THERE = "https://there.example"
    }
}
