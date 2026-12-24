package de.paulherter.swiftly.tv

import java.io.File
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * Since the TV settings are drawn from the core's tree, "Startseite" lost its way to add a library, a collection or a genre: the
 * link row the core lists for it was filtered out, so a collection could never become a row on the TV's Home. Apple TV has both rows.
 */
class TvHomeAddRowTest {
    private val page = listOf("src/main/java", "phone/src/main/java").map { File(it, "de/paulherter/swiftly/tv/TvProfile.kt") }.first { it.isFile }.readText()

    @Test fun homeOffersLibrariesAndGenresToAdd() {
        assertTrue("the core's add row is drawn", "PageId.HOME_ADD_ROW" in page)
        for (row in listOf("Reihe hinzufügen", "Genre hinzufügen"))
            assertTrue("$row opens its choices in place", Regex("""TvValueRow\(translated\("$row"\)""").containsMatchIn(page))
    }

    /** The area on the left says how many rows are on ("6 Reihen"). It is another model than the page on the right, so every change there must reach it. */
    @Test fun theRowCountOnTheLeftFollowsEveryChange() {
        assertTrue("the left column is read again", Regex("""remember\(profileVm, profileTick, liveOffered\) \{ profileVm\?\.let \{ it\.setStartLibraries\(""").containsMatchIn(page))
        assertTrue("a change on the page is reported", Regex("""LaunchedEffect\(tick\) \{ if \(tick > 0\) changed\(\) \}""").containsMatchIn(page))
        val calls = page.lines().filter { "TvCorePage(app, de.paulherter" in it || "add = TvHomeAdd(" in it }
        val home = page.substringAfter("Compartment.Home -> {").substringBefore("Compartment.Playback")
        assertTrue("the Home page: $calls", "changed = { profileTick++ }" in home)
    }
}
