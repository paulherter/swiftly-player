package de.paulherter.swiftly

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

/** The words of a guide tile (F-334, F-343): the second line goes first, and the running tile is never empty. */
class GuideWordsTest {
    private fun fit(title: Int, second: Int?, room: Int, airing: Boolean) = guideWordsFit(title, second, room, minCut = 100, cut = 120, airing = airing)

    @Test fun wordsThatFitStandWhole() = assertEquals(GuideWords(90, true), fit(60, 70, 90, airing = false))
    @Test fun aWideTileCutsItsTitle() = assertEquals(GuideWords(120, true), fit(300, 70, 150, airing = false))
    @Test fun theTimeLeftGoesBeforeTheName() = assertEquals(GuideWords(75, false), fit(60, 80, 75, airing = true))
    @Test fun aLaterTileKeepsAWholeNameToo() = assertEquals(GuideWords(75, false), fit(60, 80, 75, airing = false))
    @Test fun theRunningTileKeepsACutName() = assertEquals(GuideWords(75, false), fit(200, 80, 75, airing = true))
    @Test fun aLaterTileWithoutRoomStaysEmpty() = assertNull(fit(200, 80, 75, airing = false))

    /** The rest of F-343: three minutes left in the wide guide (6 a minute, the now line 20 from the edge), a tile of half an hour. */
    @Test fun scrolledBackAShortRunningTileShowsItsName() {
        assertEquals("at rest there is no room for words", 0f, guideShortBox(width = 176f, restVisible = 38f, visible = 38f), 0f)
        assertEquals("the whole tile shows", 168f, guideShortBox(width = 176f, restVisible = 38f, visible = 180f), 0f)
        assertEquals("half of it shows", 78f, guideShortBox(width = 176f, restVisible = 38f, visible = 90f), 0f)
        assertEquals("scrolled on, the name keeps its width and slides out with the tile", 44f, guideShortBox(width = 176f, restVisible = 56f, visible = 20f), 0f)
    }
}
