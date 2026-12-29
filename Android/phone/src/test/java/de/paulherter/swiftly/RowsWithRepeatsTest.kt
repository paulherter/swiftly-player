package de.paulherter.swiftly

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.test.assertCountEquals
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.unit.dp
import java.io.File
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** The crash of #91 in two more TV lists: a person named twice in a Seerr cast, a title twice in a playlist's grid. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class RowsWithRepeatsTest {
    @get:Rule val rule = createComposeRule()

    @Test fun aRowDrawsAPersonNamedTwice() {
        val cast = listOf("Anna Beispiel" to "Mara", "Ben Muster" to "Tom", "Anna Beispiel" to "Mara")
        rule.setContent { LazyRow { tilesWithKey(cast, { it.first + it.second }) { Box(Modifier.size(20.dp).testTag("person")) } } }
        rule.onAllNodesWithTag("person").assertCountEquals(3)
    }

    /** Phone and TV draw the Seerr cast through [tilesWithKey]. */
    @Test fun theSeerrCastUsesItOnPhoneAndTv() {
        val dir = File("src/main/java/de/paulherter/swiftly")
        for (file in listOf("SeerrPages.kt", "tv/TvSeerr.kt")) assertTrue(file, "tilesWithKey(i.cast.take(12)" in File(dir, file).readText())
    }

    /** No lazy list of the TV counts on a tile's server id: the core gives every row its own key. */
    @Test fun theTvGridUsesTheCoresRowKey() {
        val tiles = File("src/main/java/de/paulherter/swiftly/tv/TvPages.kt").readText().substringAfter("fun TvGrid(")
        assertEquals(listOf("rowKey"), Regex("""key = \{ tiles\[it]\.(\w+) }""").findAll(tiles).map { it.groupValues[1] }.toList())
    }
}
