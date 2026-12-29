package de.paulherter.swiftly.tv

import de.paulherter.swiftly.GridTile
import de.paulherter.swiftly.PagedTiles
import de.paulherter.swiftly.Season
import de.paulherter.swiftly.shared.translated
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** The rules of the TV's lists, menus and search focus, each as the Apple TV has it. */
class TvListRulesTest {
    @Test fun theSearchAsksUntilTheFocusStandsThere() {
        assertEquals(TvSearchAsk.Keys, tvSearchAsk(0, stands = false, toTile = false, tileShown = true))
        // The second time after the system has made its own move, also when it stands already.
        assertEquals(TvSearchAsk.Keys, tvSearchAsk(1, stands = true, toTile = false, tileShown = true))
        assertEquals(TvSearchAsk.Done, tvSearchAsk(2, stands = true, toTile = false, tileShown = true))
        assertEquals(TvSearchAsk.Keys, tvSearchAsk(30, stands = false, toTile = false, tileShown = false))
    }

    @Test fun backFromATitleTheSearchAsksForItsTile() {
        assertEquals(TvSearchAsk.Tile, tvSearchAsk(0, stands = false, toTile = true, tileShown = true))
        assertEquals(TvSearchAsk.Tile, tvSearchAsk(19, stands = false, toTile = true, tileShown = true))
        assertEquals("after a second the keyboard", TvSearchAsk.Keys, tvSearchAsk(20, stands = false, toTile = true, tileShown = true))
        assertEquals("a tile that is gone", TvSearchAsk.Keys, tvSearchAsk(0, stands = false, toTile = true, tileShown = false))
    }

    @Test fun aListStartsWhereItWasLeft() {
        assertEquals(1, tvListStart(listOf("a", "b", "c"), "b"))
        assertEquals(0, tvListStart(listOf("a", "b"), "gone"))
        assertEquals(0, tvListStart(listOf("a", "b"), null))
    }

    @Test fun theFocusGoesOnToTheNewPage() {
        assertEquals("c", tvFirstNew(listOf("a", "b"), listOf("a", "b", "c", "d")))
        assertEquals(null, tvFirstNew(listOf("a", "b"), listOf("a", "b")))
        assertEquals(null, tvFirstNew(emptyList(), listOf("a")))
    }

    @Test fun aSeasonIsNamedByItsNumber() {
        assertEquals(translated("Staffel %d", 2), tvSeasonName(Season("s", "Book Two", 2)))
        assertEquals("Specials", tvSeasonName(Season("s", "Specials", 0)))
        assertEquals("Extras", tvSeasonName(Season("s", "Extras")))
        // Seen on a Pixel: the phone's tab read the server's title. The name itself carries the rule now, for every page.
        val s = Season("s", "Only Murders in London", 6)
        assertEquals(translated("Staffel %d", 6), s.name)
        assertEquals("the core gets the server's own name", "Only Murders in London", s.serverName)
    }

    @Test fun anEpisodeFromStartEntersWhole() {
        assertTrue(tvEntersWhole(TvPageMove.Handover, "Episode"))
        assertFalse(tvEntersWhole(TvPageMove.Handover, "Movie"))
        assertFalse(tvEntersWhole(TvPageMove.Handover, "Series"))
        assertTrue(tvEntersWhole(TvPageMove.Whole, "Movie"))
        assertFalse(tvEntersWhole(TvPageMove.Return, "Episode"))
        assertFalse(tvEntersWhole(TvPageMove.Cut, null))
    }

    @Test fun aMenuIsDrawnUntilItHasFadedOut() {
        val menu = TvMenuFade()
        menu.open(); menu.gone()
        assertTrue(menu.opened && menu.present)
        menu.close()
        assertTrue("fading out", !menu.opened && menu.present)
        // Opened again on its way out it stays.
        menu.open(); menu.gone(); assertTrue(menu.present)
        menu.close(); menu.gone(); assertFalse(menu.present)
    }

    private class Pages(var size: Int) : PagedTiles {
        override val items get() = List(size) { GridTile("t$it", "T$it", "Movie", null, null, null, null, 0) }
        override var stillMorePresent = true
        override val reloading = false
        override val fetching = false
    }

    @Test fun aPageThatDidNotComeIsRemembered() = runBlocking {
        val list = Pages(60); val pages = TvMorePages(list)
        assertFalse(pages.failed)
        pages.ask { }
        assertTrue(pages.failed)
        pages.ask { assertTrue("the button stays while it is asked again", pages.failed); list.size = 120 }
        assertFalse(pages.failed)
        pages.ask { list.stillMorePresent = false }
        assertFalse("the end is no failure", pages.failed)
    }

    @Test fun theRetryButtonHandsTheFocusOn() {
        assertEquals("c", tvAfterMore(listOf("a", "b"), listOf("a", "b", "c"), shown = false))
        // It goes without new titles (a reload): the last tile, not nowhere.
        assertEquals("b", tvAfterMore(listOf("a", "b"), listOf("a", "b"), shown = false))
        assertNull(tvAfterMore(listOf("a", "b"), listOf("a", "b"), shown = true))
    }
}
