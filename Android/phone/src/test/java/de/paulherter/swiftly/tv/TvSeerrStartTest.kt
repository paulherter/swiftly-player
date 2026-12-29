package de.paulherter.swiftly.tv

import java.io.File
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** A title that is already requested has no request button: its page opened with nothing selected. What gets the focus instead. */
class TvSeerrStartTest {
    private val similar = listOf("movie:1", "tv:2")
    private val cast = listOf("AnnaRolle", "BerndRolle")

    private fun start(opened: String? = null, button: Boolean = false, waiting: Boolean = false, seasons: Int = 0,
                      similar: List<String> = this.similar, cast: List<String> = this.cast) =
        tvSeerrStart(opened, button, waiting, seasons, similar, cast)

    @Test fun theRequestButtonComesFirst() = assertEquals(SEERR_AT_BUTTON, start(button = true, waiting = true, seasons = 3))

    @Test fun withoutItTheFirstThingBelowTheHeader() {
        assertEquals(SEERR_AT_APPROVE, start(waiting = true, seasons = 3))
        assertEquals(SEERR_AT_SEASONS, start(seasons = 3))
        assertEquals("one season has no button", SEERR_AT_EPISODE, start(seasons = 1))
        assertEquals("aehnliche|movie:1", start())
        assertEquals("besetzung|AnnaRolle", start(similar = emptyList()))
        assertNull(start(similar = emptyList(), cast = emptyList()))
    }

    @Test fun backFromATileTheFocusIsOnThatTile() {
        for (mark in listOf(seerrSimilarMark("tv:2"), seerrCastMark("BerndRolle"))) {
            assertEquals(mark, start(opened = mark, seasons = 3))
            assertEquals(mark, start(opened = mark, button = true))
        }
        assertEquals("the tile is gone", SEERR_AT_SEASONS, start(opened = seerrSimilarMark("movie:9"), seasons = 3))
    }

    /** The page puts the requester on exactly that element, and the opened tile outlives the rebuild of the page. */
    @Test fun thePageFollowsIt() {
        val source = File("src/main/java/de/paulherter/swiftly/tv/TvSeerr.kt").readText()
        val page = source.substring(source.indexOf("fun TvSeerrDetailPage("), source.indexOf("internal fun tvSeerrStart("))
        for (piece in listOf("tvSeerrStart(comeBack, asks, waiting.isNotEmpty()", "starts(SEERR_AT_BUTTON)", "starts(SEERR_AT_APPROVE)",
                             "if (start == SEERR_AT_SEASONS) main", "starts(SEERR_AT_EPISODE)", "starts(seerrSimilarMark(t.key))", "starts(mark)",
                             "var opened by rememberSaveable", "opened = seerrSimilarMark(t.key)", "opened = mark",
                             "BackHandler { opened = null; back() }"))
            assertTrue(piece, piece in page)
    }

    /** After a request the button is gone and the page starts over (F-604). Only the wiring: where the focus lands shows on the device. */
    @Test fun afterARequestThePageStartsOver() {
        val source = File("src/main/java/de/paulherter/swiftly/tv/TvSeerr.kt").readText()
        val page = source.substring(source.indexOf("fun TvSeerrDetailPage("), source.indexOf("internal fun tvSeerrStart("))
        assertEquals("both ways into the panel", 2, page.split("tvSeerrSheetShow(app, s, null) { requested(s) }").size - 1)
        assertTrue("startOver(always = now.primary.kind != PrimaryKind.REQUEST" in page)
        assertTrue("if (always || !pageHeld[0]) main.findsTarget()" in page)
    }
}
