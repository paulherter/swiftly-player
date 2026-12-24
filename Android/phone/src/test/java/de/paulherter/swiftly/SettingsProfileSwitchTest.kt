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

    /** The settings page counts only rows with a name: a row added on the TV went missing from "5 Reihen" until Home loaded again. */
    @Test fun aChosenLibraryKeepsItsNameWhenTheSettingsAreReadAgain() {
        val disk = MapBacking(); val settings = Settings(disk)
        settings.startLibraries = listOf(StartLibraryItem("a", "Filme", false))
        // The core writes the new row into the file (ids only); the page names it and reads the settings again.
        disk.map["startBibliotheken|"] = """[{"id":"a","sammlung":false},{"id":"b","sammlung":true}]"""
        settings.libraryNamed("b", "Hafen-Abende"); settings.reloadAll()
        assertEquals(listOf("Filme", "Hafen-Abende"), settings.startLibraries.map { it.name })
    }

    private fun afterSwitch(settings: Settings) = settings.reloadAll()
}
