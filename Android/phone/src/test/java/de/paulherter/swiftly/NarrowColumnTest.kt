package de.paulherter.swiftly

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.width
import androidx.compose.runtime.mutableStateOf
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.test.getUnclippedBoundsInRoot
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.unit.dp
import de.paulherter.swiftly.design.parts.SwiftlySwitcher
import de.paulherter.swiftly.design.parts.SwiftlySwitcherMode
import de.paulherter.swiftly.design.parts.SwiftlySwitcherPerson
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/** The columns of an upright tablet's profile are narrower than a phone (F-412, F-413). */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [34], application = android.app.Application::class, qualifiers = "sw800dp-w1280dp-h800dp")
class NarrowColumnTest {
    @get:Rule val rule = createComposeRule()

    /** Three people beside the profile list: nobody is cut at the edge; where there is room the pictures stay big. */
    @Test fun threePeopleFitIntoTheNarrowColumn() {
        val room = mutableStateOf(440.dp)
        rule.setContent {
            Box(Modifier.width(room.value).testTag("column")) {
                SwiftlySwitcher(SwiftlySwitcherMode.Screen, listOf("demo", "gast", "Mara").map { SwiftlySwitcherPerson(it, it) }, pick = {})
            }
        }
        fun tile(name: String) = rule.onNodeWithContentDescription(name).getUnclippedBoundsInRoot()
        val column = rule.onNodeWithTag("column").getUnclippedBoundsInRoot()
        assertTrue("left: ${tile("demo").left}", tile("demo").left >= column.left)
        assertTrue("right: ${tile("Mara").right} of ${column.right}", tile("Mara").right <= column.right)
        val small = tile("gast").let { it.right - it.left }
        rule.runOnUiThread { room.value = 860.dp }
        rule.waitForIdle()
        assertTrue("big where it fits", tile("gast").let { it.right - it.left } > small)
    }

    /** A long name beside "Wechseln" stays on one line. */
    @Test fun theNameBesideTheButtonIsNeverBroken() {
        rule.setContent {
            Box(Modifier.testTag("one")) { AccountCardName("Mara", oneLine = true) }
            Box(Modifier.width(60.dp).testTag("long")) { AccountCardName("Maximiliane-Charlotte", oneLine = true) }
            Box(Modifier.width(60.dp).testTag("before")) { AccountCardName("Maximiliane-Charlotte", oneLine = false) }
        }
        fun height(tag: String) = rule.onNodeWithTag(tag).getUnclippedBoundsInRoot().let { (it.bottom - it.top).value }
        assertTrue("the name is too short to break: ${height("before")}", height("before") > height("one") * 1.5f)
        assertTrue("${height("long")} beside ${height("one")}", height("long") <= height("one") + 0.5f)
    }
}
