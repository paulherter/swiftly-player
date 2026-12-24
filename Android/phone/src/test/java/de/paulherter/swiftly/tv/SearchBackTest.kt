package de.paulherter.swiftly.tv

import androidx.compose.foundation.focusable
import androidx.compose.foundation.focusGroup
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.size
import androidx.compose.ui.ExperimentalComposeUiApi
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.focusProperties
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.test.assertIsFocused
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.unit.dp
import de.paulherter.swiftly.SearchState
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** 23.12., TV: Back from a title opened in the search puts the focus on its tile again, from a Seerr row and a Seerr hit too, not on the keyboard. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34], application = android.app.Application::class, qualifiers = "w960dp-h540dp-land-xhdpi")
class SearchBackTest {
    @get:Rule val rule = createComposeRule()

    private val rails = listOf(listOf("movie-1", "movie-2"), listOf("movie-2", "tv-3"))
    private val focus = SearchFocus(SearchState())

    /** The keyboard's last key beside the results, which send every focus that comes in to their first tile, as in `TvSearch`. */
    @OptIn(ExperimentalComposeUiApi::class)
    private fun page(shown: Set<String>) = rule.setContent {
        Row {
            Box(Modifier.size(20.dp).testTag("key").focusRequester(focus.key(focus.lastKey)).focusable())
            Column(Modifier.focusProperties { enter = { focus.entry(focus.hit(shown.first())) } }.focusGroup()) {
                shown.forEach { Box(Modifier.size(20.dp).testTag(it).focusRequester(focus.hit(it)).focusable()) }
            }
        }
    }

    private fun returnsTo(tile: String, shown: Set<String>) {
        focus.lastHit = tile
        page(shown)
        rule.runOnIdle { focus.toKeys() }
        rule.runOnIdle { assertTrue(focus.back(shown)) }
        rule.onNodeWithTag(tile).assertIsFocused()
    }

    @Test fun aRowOfRequestsTakesTheFocusBack() =
        returnsTo(SearchTiles.rail(0, "movie-2"), SearchTiles.shown("start", emptyList(), emptyList(), rails))
    @Test fun aLaterRowUnderTheHistoryTakesItBackInItsOwnRow() =
        returnsTo(SearchTiles.rail(1, "movie-2"), SearchTiles.shown("history", emptyList(), emptyList(), rails))
    @Test fun aSeerrHitTakesTheFocusBack() =
        returnsTo(SearchTiles.seerr("movie-9"), SearchTiles.shown("hits", listOf("a", "b"), listOf("movie-8", "movie-9"), rails))
    @Test fun anOwnHitTakesTheFocusBackAsBefore() =
        returnsTo("b", SearchTiles.shown("hits", listOf("a", "b"), listOf("movie-9"), rails))

    @Test fun aTileThatIsGoneLeavesTheFocusToTheKeyboard() {
        focus.lastHit = "gone"
        assertFalse(focus.back(SearchTiles.shown("hits", listOf("a"), emptyList(), rails)))
        assertEquals(emptySet<String>(), SearchTiles.shown("nothing", listOf("a"), listOf("b"), rails))
    }
}
