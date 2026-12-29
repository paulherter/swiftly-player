package de.paulherter.swiftly

import de.paulherter.swiftly.rustcore.AccountRef
import de.paulherter.swiftly.rustcore.PlexRouteInfo
import de.paulherter.swiftly.rustcore.ServerKind
import de.paulherter.swiftly.rustcore.host.StringPrefs
import de.paulherter.swiftly.rustcore.seerrPasswordSlot
import de.paulherter.swiftly.rustcore.seerrSessionSlot
import de.paulherter.swiftly.rustcore.seerrSessionTimeSlot
import de.paulherter.swiftly.rustcore.settingsSyncProfileSlots
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

/**
 * A Plex server that got another address keeps what is stored for it ([moveServerKeys]). No server, made-up accounts.
 *
 * Green: `./gradlew :phone:testDirectDebugUnitTest --tests '*MovedServerTest*'`
 * Red: the same after `perl -pi -e 's/put\(to, if/if (false) put(to, if/; s/vaultWrite\(slot\(new.*$//'
 * phone/src/main/java/de/paulherter/swiftly/MovedServer.kt`, undone with `git checkout -- <file>`.
 */
class MovedServerTest {
    private class Prefs(vararg entries: Pair<String, String>) : StringPrefs {
        val map = mutableMapOf(*entries)
        override fun get(key: String) = map[key]
        override fun put(key: String, value: String) { map[key] = value }
        override fun remove(key: String) { map.remove(key) }
        override fun keys(): Set<String> = map.keys.toSet()
    }

    private val from = "http://Plex.example.de:32400"
    private val to = "https://1-2-3-4.abc.plex.direct:32400"
    private val old = "http://plex.example.de:32400"

    private fun session(user: String, address: String) =
        """{"accessToken":"t","userID":"$user","userName":"Name $user","serverURL":"$address","kind":"plex",""" +
            """"plex":{"machineIdentifier":"M1","serverName":"Home","accountToken":"made-up"}}"""

    private fun move(others: Pair<Boolean, Boolean> = false to false) = MovedAccount("u1", "Name u1", from, to, others.first, others.second)

    private fun stored() = Prefs(
        "seerrServer|$old" to "where", "seerrModus|$old" to "manual", "bibliothekenAus|$old" to "[1]",
        "startBibliotheken|$old" to "[2]", "startReihenfolge|$old" to "[3]", "gesehenVonPlugin|$old" to "1",
        "profileSlotsOwner|$old" to "u1|$from", "profileSlotsOwner" to "u1|$from", "einstellungenSyncKonto" to "u1|$from",
        "profileSlotsBegun|u1|$from" to "1", "profileSlotsBegun|$old|u1|$from" to "1",
        "utSpracheParked|u1|$from" to "de", "utSpracheParked|u2|$from" to "en",
        "seerrModusParked|$old|u1|$from" to "auto", "seerrModusParked|$old|u2|$from" to "auto",
        seerrSessionTimeSlot(old, "Name u1") to "5", seerrSessionTimeSlot(old, "Name u2") to "6",
        "seerrOwnAccount|$old|name u1" to "true",
        "tonSprache" to "de", "bibliothekenAus|https://elsewhere.example.de" to "[9]",
    )

    private fun vault() = mutableMapOf<String, String?>(
        seerrSessionSlot(old, "Name u1") to "session", seerrPasswordSlot(old, "Name u1") to "word",
        seerrSessionSlot(old, "Name u2") to "session 2",
    )

    private fun core() = Prefs("seerrMoveRefused|$old|name u1" to "note", "liveTvOffered.$from#u1" to "yes")

    private fun run(account: MovedAccount, app: Prefs, vault: MutableMap<String, String?>, core: Prefs = core()) =
        moveServerKeys(account, app, core, { vault[it] }, { key, value -> if (value == null) vault.remove(key) else vault[key] = value })

    @Test fun everythingOfTheAccountIsThereUnderTheNewAddress() {
        val app = stored(); val vault = vault(); val core = core()
        val clear = run(move(), app, vault, core)
        // The accounts still name the old address here: nothing of it is gone yet.
        assertEquals("where", app.map["seerrServer|$old"])
        assertEquals("session", vault[seerrSessionSlot(old, "Name u1")])
        clear()
        for ((name, value) in listOf("seerrServer" to "where", "seerrModus" to "manual", "bibliothekenAus" to "[1]", "startBibliotheken" to "[2]",
            "startReihenfolge" to "[3]", "gesehenVonPlugin" to "1", "profileSlotsOwner" to "u1|$to")) {
            assertEquals(name, value, app.map["$name|$to"])
            assertNull(name, app.map["$name|$old"])
        }
        assertEquals("u1|$to", app.map["profileSlotsOwner"])
        assertEquals("u1|$to", app.map["einstellungenSyncKonto"])
        assertEquals("de", app.map["utSpracheParked|u1|$to"])
        assertEquals("1", app.map["profileSlotsBegun|u1|$to"])
        assertEquals("1", app.map["profileSlotsBegun|$to|u1|$to"])
        assertEquals("auto", app.map["seerrModusParked|$to|u1|$to"])
        assertEquals("5", app.map[seerrSessionTimeSlot(to, "Name u1")])
        assertEquals("true", app.map[seerrOwnAccountSlot(to, "Name u1")])
        assertNull(app.map[seerrOwnAccountSlot(old, "Name u1")])
        assertEquals("session", vault[seerrSessionSlot(to, "Name u1")])
        assertEquals("word", vault[seerrPasswordSlot(to, "Name u1")])
        assertNull(vault[seerrPasswordSlot(old, "Name u1")])
        assertEquals("note", core.map["seerrMoveRefused|$to|name u1"])
        assertEquals("yes", core.map["liveTvOffered.$to#u1"])
        // The profile slots see no switch, so nothing is parked away afterwards.
        assertEquals(0, settingsSyncProfileSlots("|$to", app.map["profileSlotsOwner|$to"], "u1|$to", kept = true, begun = true).moves.size)
        assertEquals(0, settingsSyncProfileSlots("", app.map["profileSlotsOwner"], "u1|$to", kept = true, begun = true).moves.size)
        // Another profile and another server are not touched.
        assertEquals("session 2", vault[seerrSessionSlot(old, "Name u2")])
        assertEquals("6", app.map[seerrSessionTimeSlot(old, "Name u2")])
        assertEquals("en", app.map["utSpracheParked|u2|$from"])
        assertEquals("auto", app.map["seerrModusParked|$old|u2|$from"])
        assertEquals("[9]", app.map["bibliothekenAus|https://elsewhere.example.de"])
        assertEquals("de", app.map["tonSprache"])
    }

    /** Two profiles of a Plex home: the second one follows later and must not replace what the first one has there. */
    @Test fun aProfileThatFollowsLaterIsParkedBesideTheFirst() {
        val app = stored(); val vault = vault()
        app.map["profileSlotsOwner|$to"] = "u2|$to"
        app.map["seerrModus|$to"] = "auto"
        app.map["gesehenVonPlugin|$to"] = "0"
        run(move(false to true), app, vault)()
        assertEquals("auto", app.map["seerrModus|$to"])
        assertEquals("0", app.map["gesehenVonPlugin|$to"])
        assertEquals("u2|$to", app.map["profileSlotsOwner|$to"])
        assertNull(app.map["seerrModus|$old"])
        // The switch to this profile brings them back.
        for (m in settingsSyncProfileSlots("|$to", "u2|$to", "u1|$to", kept = true, begun = true).moves) {
            val v = app.map.remove(m.from)
            if (v != null) app.map[m.to] = v else app.map.remove(m.to)
        }
        assertEquals("manual", app.map["seerrModus|$to"])
        assertEquals("where", app.map["seerrServer|$to"])
    }

    /**
     * The profile that stays at the old address was parked there when this one took the entries over. Without the owner's name its
     * switch back finds nothing to bring back.
     * Red: the same command after `perl -pi -e 's/carry\(key, to, keep = account.othersAtFrom\) \/\/ owner/carry(key, to)/'
     * phone/src/main/java/de/paulherter/swiftly/MovedServer.kt`.
     */
    @Test fun theProfileThatStaysGetsItsParkedEntriesBack() {
        for (taken in listOf(false, true)) {
            val app = stored(); val vault = vault()
            if (taken) app.map["profileSlotsOwner|$to"] = "u3|$to"
            run(move(true to taken), app, vault)()
            assertEquals("u1|$from", app.map["profileSlotsOwner|$old"])
            for (m in settingsSyncProfileSlots("|$old", app.map["profileSlotsOwner|$old"], "u2|$from", kept = true, begun = true).moves) {
                val v = app.map.remove(m.from)
                if (v != null) app.map[m.to] = v else app.map.remove(m.to)
            }
            assertEquals("auto", app.map["seerrModus|$old"])
        }
        // Nobody is left there: the name goes too.
        val app = stored()
        run(move(), app, vault())()
        assertNull(app.map["profileSlotsOwner|$old"])
    }

    @Test fun aSignedOutSeerrStaysSignedOut() {
        val app = stored()
        val vault = mutableMapOf<String, String?>(seerrSessionSlot(to, "Name u1") to "from long ago")
        run(move(), app, vault)()
        assertEquals(emptyMap<String, String?>(), vault)
    }

    /**
     * Two profiles of one server have the same address: a search started for the first one ends after the switch to the second.
     * Red: the same command after `perl -pi -e 's/if \(current != searched\)/if (current?.baseUrl != searched.baseUrl)/'
     * phone/src/main/java/de/paulherter/swiftly/MovedServer.kt`.
     */
    @Test fun aSearchThatEndsAfterASwitchChangesNothingOfTheOtherProfile() {
        fun account(user: String) = AccountRef(from, user, "token $user", ServerKind.PLEX, "d", "M1", "made-up")
        val route = PlexRouteInfo(to, false, false, "token of u1")
        val switched = session("u2", from)
        assertNull(sessionAt(route, account("u1"), account("u2"), switched))
        assertNull(sessionAt(route, account("u1"), null, null))
        // Still the same account: the session goes along.
        val moved = JSONObject(sessionAt(route, account("u1"), account("u1"), session("u1", from))!!)
        assertEquals("u1", moved.getString("userID"))
        assertEquals(to, moved.getString("serverURL"))
        assertEquals("token of u1", moved.getString("accessToken"))
        assertEquals(false, moved.getJSONObject("plex").getBoolean("isLocal"))
    }

    @Test fun whatMovedIsReadFromTheAccounts() {
        val first = KernRules.bundleFromSession(session("u1", from))
        val id = KernRules.bundleActiveId(first)
        assertEquals(move(), movedAccount(first, id, session("u1", to)))
        val both = KernRules.bundleRecord(session("u2", from), first)
        assertEquals(move(true to false), movedAccount(both, id, session("u1", to)))
        val ahead = KernRules.bundleRecord(session("u2", to), first)
        assertEquals(move(false to true), movedAccount(ahead, id, session("u1", to)))
        // Only the token is new, or the account is gone.
        assertNull(movedAccount(first, id, session("u1", from)))
        assertNull(movedAccount(first, "someone", session("u1", to)))
    }
}
