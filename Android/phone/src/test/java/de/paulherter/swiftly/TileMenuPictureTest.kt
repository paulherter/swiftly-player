package de.paulherter.swiftly

import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.unit.dp
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/**
 * ub-thumbs2 #66: the core now guesses an untagged Primary for every item type, and the server answers 404 where there is
 * none. A tile whose picture is missing shows the placeholder symbol on every surface, also in the tile menu's preview.
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class TileMenuPictureTest {
    @get:Rule val rule = createComposeRule()

    @Test fun aTileWithoutAPictureShowsThePlaceholderInTheMenuPreview() {
        rule.setContent { TileMenuPicture(null, 220.dp, 330.dp) }
        rule.onNodeWithTag("tile-picture-fallback").assertIsDisplayed()
    }
}
