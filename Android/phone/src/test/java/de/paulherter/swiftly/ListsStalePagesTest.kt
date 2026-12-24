package de.paulherter.swiftly

import java.io.File
import org.junit.Assert.assertEquals
import org.junit.Test

/**
 * F-426: a switch that changes what lists show ("Leere Serien", "Fehlende Folgen", "Sammlungen im Querformat") reaches the pages that stand.
 * The core's own models follow by themselves; a page that reads a finished answer has to listen for `listsStale`.
 */
class ListsStalePagesTest {
    private val folder = listOf("src/main/java/de/paulherter/swiftly", "phone/src/main/java/de/paulherter/swiftly")
        .map(::File).first { it.isDirectory }

    @Test fun pagesWithFinishedAnswersFollowTheSwitches() {
        val follow = folder.walk().filter { it.extension == "kt" && it.name != "ListsStale.kt" && "followListsStale(app" in it.readText() }
            .map { it.name }.toSortedSet()
        assertEquals(sortedSetOf("LibraryPage.kt", "SeriesPage.kt", "StartPage.kt", "TvCollection.kt", "TvPages.kt", "TvSeries.kt", "TvStart.kt"), follow)
    }
}
