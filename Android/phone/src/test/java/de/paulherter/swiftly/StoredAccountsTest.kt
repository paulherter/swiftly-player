package de.paulherter.swiftly

import de.paulherter.swiftly.rustcore.SecretException
import de.paulherter.swiftly.rustcore.SecretStore
import org.json.JSONArray
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

/** F-15 on Android: a sign-in while the stored list cannot be read keeps the new account and leaves the old ones. */
class StoredAccountsTest {
    private class Vault : SecretStore {
        val kept = HashMap<String, String>()
        var locked = emptySet<String>()
        override fun get(name: String): String? { if (name in locked) throw SecretException.Unreadable("locked"); return kept[name] }
        override fun set(name: String, value: String) { kept[name] = value }
        override fun remove(name: String) { kept.remove(name) }
    }

    private fun session(user: String) =
        """{"accessToken":"token-$user","userID":"$user","userName":"$user","serverURL":"https://s.example"}"""

    private fun names(bundle: String?): List<String> {
        val servers = JSONArray(KernRules.bundleOverview(bundle.orEmpty()))
        return (0 until servers.length()).flatMap { i ->
            servers.getJSONObject(i).getJSONArray("konten").let { k -> (0 until k.length()).map { k.getJSONObject(it).getString("name") } }
        }
    }

    private fun lockedVault(): Vault {
        val vault = Vault()
        StoredAccounts(vault).write(KernRules.bundleRecord(session("anna"), ""))
        vault.locked = setOf("kontenGesamt")
        return vault
    }

    /** F-142: a sign-out the disk or the Keystore did not take leaves both accounts, also for the next start. */
    @Test fun aSignOutThatIsNotSavedKeepsTheAccounts() {
        val vault = object : SecretStore {
            val kept = HashMap<String, String>()
            var sealFails = false
            override fun get(name: String): String? = kept[name]
            override fun set(name: String, value: String) {
                if (sealFails) { sealFails = false; throw SecretException.Unwritable("busy") }
                kept[name] = value
            }
            override fun remove(name: String) { kept.remove(name) }
        }
        var full = false
        val accounts = StoredAccounts(vault) { !full }
        val two = KernRules.bundleRecord(session("ben"), KernRules.bundleRecord(session("anna"), ""))
        accounts.write(two)
        val rest = KernRules.bundleRemoved(two, KernRules.bundleActiveId(two))

        full = true
        assertEquals(false, accounts.change { rest })
        assertEquals(two, accounts.read())
        assertEquals(false, accounts.change { null })
        assertEquals(two, StoredAccounts(vault).read())
        full = false
        vault.sealFails = true
        assertEquals(false, accounts.change { rest })
        assertEquals(two, accounts.read())

        assertEquals(true, accounts.change { rest })
        assertEquals(listOf("anna"), names(accounts.read()))
        assertEquals(true, accounts.change { null })
        assertNull(StoredAccounts(vault).read())
    }

    @Test fun aSignInWhileLockedJoinsTheOldAccounts() {
        val vault = lockedVault()
        val old = vault.kept.getValue("kontenGesamt")
        val accounts = StoredAccounts(vault)
        val before = accounts.read()
        assertNull(before)
        // The vault opens between the read and the write: the list made without the old accounts must still not replace them.
        vault.locked = emptySet()
        accounts.write(KernRules.bundleRecord(session("ben"), before.orEmpty()))
        assertEquals("nothing is written over the list", old, vault.kept["kontenGesamt"])

        assertEquals(listOf("anna", "ben"), names(accounts.read()))
        assertEquals("ben", org.json.JSONObject(KernRules.bundleActive(accounts.read()!!)).getString("userName"))
        assertNull(vault.kept["kontenGesamt.neu"])
        assertEquals(listOf("anna", "ben"), names(StoredAccounts(vault).read()))
    }

    @Test fun signingTheNewAccountOutLeavesTheLockedOnes() {
        val vault = lockedVault()
        val accounts = StoredAccounts(vault)
        accounts.read()
        accounts.write(KernRules.bundleRecord(session("ben"), ""))
        assertEquals(listOf("ben"), names(accounts.read()))
        accounts.write(null)
        assertNull(accounts.read())
        vault.locked = emptySet()
        assertEquals(listOf("anna"), names(accounts.read()))
    }

    /** Ben signed in while the vault was locked; the app starts again with the vault still locked. */
    @Test fun aWaitingAccountSurvivesMoreStartsWhileLocked() {
        val vault = lockedVault()
        StoredAccounts(vault).run { read(); write(KernRules.bundleRecord(session("ben"), "")) }
        vault.locked = setOf("kontenGesamt", "kontenGesamt.neu")
        val second = StoredAccounts(vault)
        assertNull(second.read())
        second.write(null)
        // The vault opens between the read and the write: Ben's entry was never read, so it is not replaced.
        vault.locked = emptySet()
        second.write(KernRules.bundleRecord(session("carla"), ""))
        assertEquals(listOf("anna", "ben", "carla"), names(second.read()))
        assertEquals(setOf("kontenGesamt"), vault.kept.keys)
    }

    /** A change is made from the list as it is now: accounts that become readable just before a sign-out are not lost with it. */
    @Test fun aSignOutAfterTheVaultOpenedKeepsTheAccountsThatWereLocked() {
        val vault = lockedVault()
        val accounts = StoredAccounts(vault)
        accounts.read()
        val ben = KernRules.bundleRecord(session("ben"), "")
        accounts.write(ben)
        vault.locked = emptySet()
        assertEquals(true, accounts.change { list -> list?.let { KernRules.bundleRemoved(it, KernRules.bundleActiveId(ben)) } })
        assertEquals(listOf("anna"), names(accounts.read()))
    }

    /** Every waiting entry is there and none can be read: a start without a sign-in removes none of them. */
    @Test fun anEntryNobodyReadIsNeverRemoved() {
        val vault = lockedVault()
        val waiting = listOf("kontenGesamt.neu", "kontenGesamt.neu.2", "kontenGesamt.neu.3", "kontenGesamt.neu.4")
        waiting.forEach { vault.kept[it] = KernRules.bundleRecord(session("ben"), "") }
        vault.locked = waiting.toSet() + "kontenGesamt"
        StoredAccounts(vault).run { read(); write(null) }
        assertEquals(waiting.toSet() + "kontenGesamt", vault.kept.keys)
    }

    private fun fixture(name: String): String {
        val path = "crates/swiftly-uniffi/tests/fixtures/update-1.1.1/$name"
        return generateSequence(java.io.File("").absoluteFile) { it.parentFile }.map { java.io.File(it, path) }.first { it.isFile }.readText()
    }

    /** F-01: the update takes the list 1.1.1.1 left (every kind), and the one of 1.0.9 that 1.1.1.1 never wrote anew. */
    @Test fun theListOfAnOlderVersionStaysSignedIn() {
        for ((name, expected, active) in listOf(
            Triple("android-accounts.json", listOf("anna", "ben", "pia"), "anna"),
            Triple("android-accounts-1.0.9.json", listOf("anna", "ben"), "ben"),
        )) {
            val vault = Vault()
            vault.kept["konten"] = fixture(name)
            val list = StoredAccounts(vault).read()
            assertEquals(name, expected, names(list))
            assertEquals(name, active, org.json.JSONObject(KernRules.bundleActive(list!!)).getString("userName"))
            assertEquals(name, setOf("kontenGesamt"), vault.kept.keys)
            assertEquals(name, list, StoredAccounts(vault).read())
        }
    }

    /** The old list cannot be read at the first start after the update: a sign-in then does not take its place. */
    @Test fun anOldListThatIsLockedAtFirstJoinsLater() {
        val vault = Vault()
        vault.kept["konten"] = fixture("android-accounts-1.0.9.json")
        vault.locked = setOf("konten")
        val accounts = StoredAccounts(vault)
        assertNull(accounts.read())
        accounts.write(KernRules.bundleRecord(session("carla"), ""))
        vault.locked = emptySet()
        assertEquals(listOf("anna", "ben", "carla"), names(accounts.read()))
        assertEquals(setOf("kontenGesamt"), vault.kept.keys)
    }

    /** An old text next to the new list never signs anybody in again after the last sign-out. */
    @Test fun anOldListIsNotTakenAfterTheSignOut() {
        val vault = Vault()
        vault.kept["konten"] = fixture("android-accounts-1.0.9.json")
        vault.kept["kontenGesamt"] = KernRules.bundleRecord(session("carla"), "")
        assertEquals(true, StoredAccounts(vault).change { null })
        assertNull(StoredAccounts(vault).read())
    }
}
