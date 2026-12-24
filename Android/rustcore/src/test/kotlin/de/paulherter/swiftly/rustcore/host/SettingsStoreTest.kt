package de.paulherter.swiftly.rustcore.host

import de.paulherter.swiftly.rustcore.SettingValue
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File

private class Prefs : StringPrefs {
    val map = LinkedHashMap<String, String>()
    override fun get(key: String) = map[key]
    override fun put(key: String, value: String) { map[key] = value }
    override fun remove(key: String) { map.remove(key) }
    override fun keys(): Set<String> = map.keys
}

/** Old Android preferences hold everything as strings; the typed store must read them and write them back unchanged. */
class SettingsStoreTest {
    private val prefs = Prefs()
    private val store = AndroidSettingsStore(prefs)

    /** An old preference file, written by `Store.remember` with the string forms of `Settings.kt`. */
    private fun oldFile() {
        prefs.map.putAll(
        mapOf(
            "immerDirectPlay" to "0", "bitratenGrenze" to "20", "querformatFest" to "1", "zurueckSek" to "15",
            "tonSprache" to "deu", "utAussehen" to """{"groesse":3}""", "naechsteAuto" to "1",
            "startReihen" to """["fortsetzen","neu"]""", "startAus" to "[]",
            "utJeTitel" to """{"a|1":"eng"}""", "einstellungenSyncZeit" to "1762600000.5",
            "gesehenVon" to "0", "sortierung.filme" to "datum", "filter.filme" to "alle",
            "startBibliotheken|srv" to """[{"id":"x"}]""", "immerDirectPlay|srv" to "1",
            // not settings: must never be listed
            "konten.tresor" to "AAAA", "de.paulherter.swiftly.deviceID" to "abc", "sitzung" to "x",
        ),
        )
        // the app moves the old name once at start (SwiftlyApplication); the store was built before this file existed
        AndroidSettingsStore.migrate(prefs)
    }

    @Test fun oldStringsReadAsTheirTypes() {
        oldFile()
        assertEquals(SettingValue.Bool(false), store.get("immerDirectPlay"))
        assertEquals(SettingValue.Int(20), store.get("bitratenGrenze"))
        assertEquals(SettingValue.Bool(true), store.get("querformatFest"))
        assertEquals(SettingValue.Int(15), store.get("zurueckSek"))
        assertEquals(SettingValue.Text("deu"), store.get("tonSprache"))
        assertEquals(SettingValue.Bool(true), store.get("naechsteAuto"))
        assertEquals(SettingValue.Items(listOf("fortsetzen", "neu")), store.get("startReihen"))
        assertEquals(SettingValue.Items(emptyList()), store.get("startAus"))
        assertEquals(SettingValue.Pairs(mapOf("a|1" to "eng")), store.get("utJeTitel"))
        assertEquals(SettingValue.Double(1762600000.5), store.get("einstellungenSyncZeit"))
        assertEquals(SettingValue.Bool(false), store.get("gesehenVonAn"))
        assertEquals(SettingValue.Text("datum"), store.get("sortierung.filme"))
        assertEquals(SettingValue.Bool(true), store.get("immerDirectPlay|srv"))
        assertArrayEquals("""{"groesse":3}""".toByteArray(), (store.get("utAussehen") as SettingValue.Data).value)
        assertArrayEquals("""[{"id":"x"}]""".toByteArray(), (store.get("startBibliotheken|srv") as SettingValue.Data).value)
        assertNull(store.get("einstellungenSyncKonto"))
    }

    @Test fun valuesThatDoNotFitTheirTypeReadAsAbsent() {
        prefs.put("immerDirectPlay", "vielleicht"); prefs.put("bitratenGrenze", "viel"); prefs.put("startReihen", "kein json")
        assertNull(store.get("immerDirectPlay")); assertNull(store.get("bitratenGrenze")); assertNull(store.get("startReihen"))
    }

    @Test fun writesKeepTheOldStringForms() {
        store.set("immerDirectPlay", SettingValue.Bool(true))
        store.set("bitratenGrenze", SettingValue.Int(8))
        store.set("startReihen", SettingValue.Items(listOf("a", "b")))
        store.set("utAussehen", SettingValue.Data("""{"x":1}""".toByteArray()))
        store.set("utJeTitel", SettingValue.Pairs(mapOf("k" to "v")))
        store.set("einstellungenSyncZeit", SettingValue.Double(5.0))
        store.set("gesehenVonAn", SettingValue.Bool(false))
        assertEquals("1", prefs.get("immerDirectPlay"))
        assertEquals("8", prefs.get("bitratenGrenze"))
        assertEquals("""["a","b"]""", prefs.get("startReihen"))
        assertEquals("""{"x":1}""", prefs.get("utAussehen"))
        assertEquals("""{"k":"v"}""", prefs.get("utJeTitel"))
        assertEquals("5.0", prefs.get("einstellungenSyncZeit"))
        assertEquals("0", prefs.get("gesehenVonAn"))
        assertNull(prefs.get("gesehenVon"))
    }

    @Test fun oldWatchersNameMovesOnce() {
        prefs.put("gesehenVon", "0")
        AndroidSettingsStore.migrate(prefs)
        assertEquals("0", prefs.get("gesehenVonAn")); assertNull(prefs.get("gesehenVon"))
        prefs.put("gesehenVon", "1"); AndroidSettingsStore.migrate(prefs)
        assertEquals("0", prefs.get("gesehenVonAn"))
    }

    /** F-418: the closed arrival cards of older versions (`70,71`) become lists, each under its own profile's key, once. */
    @Test fun oldClosedArrivalsBecomeListsWhereTheyLie() {
        val old = mapOf("seerrArrivalDismissed" to "70,71", "seerrArrivalDismissedParked|u|http://a" to "80", "seerrArrivalDismissedKept" to "90,91,")
        val new = mapOf("seerrArrivalDismissed" to """["70","71"]""", "seerrArrivalDismissedParked|u|http://a" to """["80"]""",
            "seerrArrivalDismissedKept" to """["90","91"]""")
        old.forEach { (k, v) -> prefs.put(k, v) }
        repeat(2) {
            AndroidSettingsStore.migrate(prefs)
            new.forEach { (k, v) -> assertEquals(k, v, prefs.get(k)) }
        }
        assertEquals(SettingValue.Items(listOf("80")), store.get("seerrArrivalDismissedParked|u|http://a"))
    }

    /** The values of a profile that is not in front, and those from before the update, are what their setting is. */
    @Test fun parkedValuesReadAsTheirSettings() {
        prefs.put("naechsteAutoParked|u|http://a", "1"); prefs.put("startReihenParked||http://a|u|http://a", """["a"]""")
        prefs.put("endzeitImPlayerKept", "0"); prefs.put("einstellungenSyncZeitParked|u|http://a", "5"); prefs.put("vorSekParked|u|http://a", "30")
        assertEquals(SettingValue.Bool(true), store.get("naechsteAutoParked|u|http://a"))
        assertEquals(SettingValue.Items(listOf("a")), store.get("startReihenParked||http://a|u|http://a"))
        assertEquals(SettingValue.Bool(false), store.get("endzeitImPlayerKept"))
        assertEquals(SettingValue.Double(5.0), store.get("einstellungenSyncZeitParked|u|http://a"))
        assertEquals(SettingValue.Int(30), store.get("vorSekParked|u|http://a"))
    }

    @Test fun binaryDataSurvivesARoundTrip() {
        val bytes = byteArrayOf(0, -1, -2, 5)
        store.set("letzterServer", SettingValue.Data(bytes))
        assertArrayEquals(bytes, (store.get("letzterServer") as SettingValue.Data).value)
    }

    @Test fun keysListsOnlySettings() {
        oldFile()
        val keys = store.keys()
        assertTrue("immerDirectPlay" in keys && "gesehenVonAn" in keys && "sortierung.filme" in keys && "immerDirectPlay|srv" in keys)
        assertTrue(keys.none { it.endsWith(".tresor") || it == "sitzung" || it.contains("deviceID") })
    }

    @Test fun pluginServersAreOneListOfFlags() {
        prefs.put("gesehenVonPlugin|a", "1"); prefs.put("gesehenVonPlugin|b", "0")
        assertEquals(SettingValue.Items(listOf("a")), store.get("gesehenVonServer"))
        store.set("gesehenVonServer", SettingValue.Items(listOf("c")))
        assertEquals("1", prefs.get("gesehenVonPlugin|c")); assertNull(prefs.get("gesehenVonPlugin|a"))
        assertEquals("0", prefs.get("gesehenVonPlugin|b"))
    }

    @Test fun removeAndChangeNotification() {
        val seen = ArrayList<String>()
        val s = AndroidSettingsStore(prefs) { seen += it }
        s.set("fortschritt", SettingValue.Bool(false)); s.remove("fortschritt")
        assertEquals(listOf("fortschritt", "fortschritt"), seen)
        assertNull(prefs.get("fortschritt"))
    }

    /** Live TV can be switched off: the old string forms of the new keys must read as their types, not as text. */
    @Test fun liveKeysReadAsTheirTypes() {
        prefs.map.putAll(mapOf(
            "liveAktiv" to "0", "liveFavoritenZuerst" to "1", "liveStart" to "letzter", "liveMinZellenMinuten" to "30",
            "liveVersteckt|srv" to """["a","b"]""", "liveGruppe|srv" to "g1",
        ))
        assertEquals(SettingValue.Bool(false), store.get("liveAktiv"))
        assertEquals(SettingValue.Bool(true), store.get("liveFavoritenZuerst"))
        assertEquals(SettingValue.Text("letzter"), store.get("liveStart"))
        assertEquals(SettingValue.Int(30), store.get("liveMinZellenMinuten"))
        assertEquals(SettingValue.Items(listOf("a", "b")), store.get("liveVersteckt|srv"))
        assertEquals(SettingValue.Text("g1"), store.get("liveGruppe|srv"))
    }

    /** The table is the registry of the Rust crate: same names, same types. */
    @Test fun tableMatchesTheRustRegistry() {
        var dir: File? = File("").absoluteFile
        while (dir != null && !File(dir, "crates/swiftly-settings/src/keys.rs").exists()) dir = dir.parentFile
        // Not a full checkout (no crates/ next to Android/): not checked, and never silently under SWIFTLY_REQUIRE=1.
        check(dir != null || System.getenv("SWIFTLY_REQUIRE") != "1") {
            "SKIPPED (not checked) but SWIFTLY_REQUIRE=1 forbids skipping: crates/swiftly-settings/src/keys.rs not found"
        }
        assumeTrue("crates/swiftly-settings/src/keys.rs not found (SKIPPED, not checked)", dir != null)
        val text = File(dir!!, "crates/swiftly-settings/src/keys.rs").readText()
        val rows = Regex("""^\s+[A-Z_0-9]+: ([^=]+?) = .*?"([^"]+)", \w+,""", RegexOption.MULTILINE).findAll(text).toList()
        val kind = mapOf(
            "bool" to AndroidSettingsStore.Kind.BOOL, "Option<bool>" to AndroidSettingsStore.Kind.BOOL,
            "i64" to AndroidSettingsStore.Kind.INT, "f64" to AndroidSettingsStore.Kind.DOUBLE,
            "Option<f64>" to AndroidSettingsStore.Kind.DOUBLE, "String" to AndroidSettingsStore.Kind.TEXT,
            "Option<String>" to AndroidSettingsStore.Kind.TEXT, "Option<Vec<u8>>" to AndroidSettingsStore.Kind.DATA,
            "Vec<String>" to AndroidSettingsStore.Kind.LIST, "Option<BTreeMap<String, String>>" to AndroidSettingsStore.Kind.MAP,
        )
        assertTrue(rows.size > 60)
        for (r in rows) assertEquals(r.groupValues[2], kind[r.groupValues[1].trim()], AndroidSettingsStore.TYPES[r.groupValues[2]])
        assertEquals(rows.size, AndroidSettingsStore.TYPES.size)
    }
}
