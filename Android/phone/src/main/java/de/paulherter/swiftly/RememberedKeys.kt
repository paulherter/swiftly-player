package de.paulherter.swiftly

import de.paulherter.swiftly.rustcore.KeyValueStore
import de.paulherter.swiftly.rustcore.LibraryFilter
import de.paulherter.swiftly.rustcore.RememberGenre
import de.paulherter.swiftly.rustcore.Sorting

/**
 * **The core's remembered sort, filter and Merkliste kind live where the app always kept them** (`Stores.swift`, `place(_:)` on Apple):
 * `sortierung.*`, `filter.*` and `gattung.merkliste` are plain texts in the app's own preference file under the very same names, so an older
 * stored order is simply there for the core and nothing is copied. Every other key (`richtung.*`, `jahre.*`, `sprache.*`, the caches) goes
 * to [other], the core's own file. Writes go through the app's store so the settings sync is told as before.
 */
class AppKeysStore(
    private val app: SettingsBacking,
    private val forget: (String) -> Unit,
    private val other: KeyValueStore,
) : KeyValueStore {
    override fun get(key: String): ByteArray? {
        if (!ownsKey(key)) return other.get(key)
        // The core reads an older Android filter text (`alle|j2010-2019|sdeu`) itself (`LibraryState::new`).
        return app.rememberValue(key)?.toByteArray()
    }

    override fun set(key: String, value: ByteArray) {
        if (ownsKey(key)) app.remember(key, String(value)) else other.set(key, value)
    }

    override fun remove(key: String) {
        if (ownsKey(key)) forget(key) else other.remove(key)
    }

    companion object {
        /** The keys that stay in the app's file, with the names the core uses (`library_state.rs`, `LibraryVm`). */
        fun ownsKey(key: String): Boolean = key.startsWith("sortierung.") || key.startsWith("filter.") || key == "gattung.merkliste"
    }
}

/** The page's words for the core's enums (the raw values of `library_filter.rs`). */
object RememberedWords {
    fun sorting(raw: String): Sorting = when (raw) {
        "name" -> Sorting.NAME
        "bewertung" -> Sorting.RATING
        "erscheinung" -> Sorting.ERSCHEINUNG
        else -> Sorting.LATEST
    }
    fun sortingRaw(s: Sorting): String = when (s) {
        Sorting.NAME -> "name"
        Sorting.LATEST -> "neueste"
        Sorting.RATING -> "bewertung"
        Sorting.ERSCHEINUNG -> "erscheinung"
    }
    fun filterRaw(f: LibraryFilter): String = when (f) {
        LibraryFilter.ALL -> "alle"
        LibraryFilter.BEGUN -> "angefangen"
        LibraryFilter.WATCHLIST -> "merkliste"
        LibraryFilter.UNWATCHED -> "ungesehen"
    }
    /** The page's filter value (`alle|j2010-2019|sdeu`) from the core's status. */
    fun filterValue(status: LibraryFilter, from: Int?, to: Int?, language: String?): String =
        filterRaw(status) + (if (from != null && to != null) "|j$from-$to" else "") + (if (language != null) "|s$language" else "")
    /** The Merkliste kind as the page names it: the library kind (`movies`, `tvshows`), empty for both. */
    fun kindRaw(k: RememberGenre): String = when (k) { RememberGenre.ALL -> ""; RememberGenre.MOVIES -> "movies"; RememberGenre.SERIES_LIST -> "tvshows" }
    fun kind(raw: String): RememberGenre = when (raw) { "movies" -> RememberGenre.MOVIES; "tvshows" -> RememberGenre.SERIES_LIST; else -> RememberGenre.ALL }
}
