package de.paulherter.swiftly

import org.junit.Assert.assertEquals
import org.junit.Test

private class MapBacking : SettingsBacking {
    val map = HashMap<String, String>()
    override fun rememberValue(key: String) = map[key]
    override fun remember(key: String, value: String) { map[key] = value }
}

/** u4-11: the in-memory settings cache must show the new profile's values after a profile switch, without a restart. */
class SettingsProfileSwitchTest {
    @Test fun perProfileKeysShowTheNewProfileAfterASwitch() {
        val disk = MapBacking()
        disk.map["bitratenGrenze"] = "20"; disk.map["tonSprache"] = "deu"; disk.map["querformatFest"] = "0"
        disk.map["startReihen"] = """["a"]"""
        val settings = Settings(disk)
        assertEquals(20, settings.bitratesLimit)
        // The switch: the core moves the other profile's values into the preference file (`scopeProfileSlots`).
        disk.map["bitratenGrenze"] = "8"; disk.map["tonSprache"] = "eng"; disk.map.remove("querformatFest")
        disk.map["startReihen"] = """["b","c"]"""
        afterSwitch(settings)
        assertEquals(8, settings.bitratesLimit)
        assertEquals("eng", settings.audioLanguage)
        assertEquals(true, settings.landscapeFixed) // absent for the new profile: the default
        assertEquals(listOf("b", "c"), settings.startRails)
    }

    private fun afterSwitch(settings: Settings) = settings.reloadAll()
}
