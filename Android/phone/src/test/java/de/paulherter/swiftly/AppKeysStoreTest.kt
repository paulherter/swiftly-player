package de.paulherter.swiftly

import de.paulherter.swiftly.rustcore.KeyValueStore
import de.paulherter.swiftly.rustcore.LibraryFilter
import de.paulherter.swiftly.rustcore.RememberGenre
import de.paulherter.swiftly.rustcore.Sorting
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

private class AppFile : SettingsBacking {
    val map = HashMap<String, String>()
    override fun rememberValue(key: String) = map[key]
    override fun remember(key: String, value: String) { map[key] = value }
}

private class CoreFile : KeyValueStore {
    val map = HashMap<String, ByteArray>()
    override fun get(key: String) = map[key]
    override fun set(key: String, value: ByteArray) { map[key] = value }
    override fun remove(key: String) { map.remove(key) }
}

/** The core reads the order an older build stored, under the same name, and nothing is copied (Apple: `testOlderStoredOrderIsKept`). */
class AppKeysStoreTest {
    private fun store(app: AppFile, core: CoreFile) = AppKeysStore(app, { app.map.remove(it) }, core)

    @Test fun olderStoredOrderIsKept() {
        val app = AppFile().apply { map["sortierung.movies"] = "bewertung"; map["filter.movies"] = "ungesehen"; map["gattung.merkliste"] = "tvshows" }
        val core = CoreFile()
        val s = store(app, core)
        assertArrayEquals("bewertung".toByteArray(), s.get("sortierung.movies"))
        assertArrayEquals("ungesehen".toByteArray(), s.get("filter.movies"))
        assertArrayEquals("tvshows".toByteArray(), s.get("gattung.merkliste"))
        assertEquals("nothing is copied into the core's file", 0, core.map.size)
    }

    @Test fun olderFilterTextWithYearsAndLanguageIsHandedToTheCoreWhole() {
        val app = AppFile().apply { map["filter.tvshows"] = "angefangen|j2010-2019|sdeu" }
        assertArrayEquals("angefangen|j2010-2019|sdeu".toByteArray(), store(app, CoreFile()).get("filter.tvshows"))
    }

    @Test fun coreWritesLandInTheAppFileUnderTheSameName() {
        val app = AppFile(); val core = CoreFile(); val s = store(app, core)
        s.set("sortierung.movies", "name".toByteArray())
        s.set("filter.movies", "alle".toByteArray())
        assertEquals("name", app.map["sortierung.movies"])
        assertEquals("alle", app.map["filter.movies"])
        assertEquals(0, core.map.size)
    }

    @Test fun otherKeysStayInTheCoresOwnFile() {
        val app = AppFile(); val core = CoreFile(); val s = store(app, core)
        s.set("richtung.movies", "ab".toByteArray())
        s.set("jahre.movies", "2010-2019".toByteArray())
        assertEquals(0, app.map.size)
        assertArrayEquals("ab".toByteArray(), core.map["richtung.movies"])
        s.remove("richtung.movies")
        assertNull(s.get("richtung.movies"))
    }

    @Test fun removeOfAnOwnKeyForgetsItInTheAppFile() {
        val app = AppFile().apply { map["gattung.merkliste"] = "movies" }
        store(app, CoreFile()).remove("gattung.merkliste")
        assertNull(app.map["gattung.merkliste"])
    }

    @Test fun wordsRoundTrip() {
        Sorting.entries.forEach { assertEquals(it, RememberedWords.sorting(RememberedWords.sortingRaw(it))) }
        RememberGenre.entries.forEach { assertEquals(it, RememberedWords.kind(RememberedWords.kindRaw(it))) }
        assertEquals("ungesehen|j2010-2019|sdeu", RememberedWords.filterValue(LibraryFilter.UNWATCHED, 2010, 2019, "deu"))
        assertEquals("alle", RememberedWords.filterValue(LibraryFilter.ALL, null, null, null))
    }
}
