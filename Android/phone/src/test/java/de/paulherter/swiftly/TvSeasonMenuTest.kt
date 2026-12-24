package de.paulherter.swiftly

import androidx.compose.foundation.focusable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.assertIsFocused
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.isFocused
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.performKeyInput
import androidx.compose.ui.test.pressKey
import androidx.compose.ui.test.isRoot
import androidx.compose.ui.test.printToString
import androidx.compose.ui.unit.dp
import androidx.test.platform.app.InstrumentationRegistry
import de.paulherter.swiftly.tv.TvCapsuleWithPanel
import de.paulherter.swiftly.tv.TvSectionKind
import de.paulherter.swiftly.tv.TvSectionPage
import de.paulherter.swiftly.tv.TvSections
import de.paulherter.swiftly.tv.tvSection
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** #86, the series page on Android TV: Down to a row that is in view moves the focus only, and the season menu opens on the current season. */
@OptIn(ExperimentalTestApi::class)
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34], application = android.app.Application::class, qualifiers = "w960dp-h540dp-land-xhdpi")
class TvSeasonMenuTest {
    @get:Rule val rule = createComposeRule()

    /** A TV has no touch: every window, the menu's too, starts with the remote. */
    @Before fun theRemoteLeads() = InstrumentationRegistry.getInstrumentation().setInTouchMode(false)

    private val header = FocusRequester(); private val episodes = FocusRequester(); private val cast = FocusRequester()
    private lateinit var page: TvSections

    private var episodesHeight by mutableStateOf(200)

    private fun page(headerHeight: Int) = rule.setContent {
        TvSectionPage { a ->
            page = a
            Box(Modifier.tvSection(a, "kopf", TvSectionKind.Header).height(headerHeight.dp).fillMaxWidth()) { Box(Modifier.focusRequester(header).focusable().height(40.dp)) }
            Box(Modifier.tvSection(a, "folgen", TvSectionKind.NearHeader).height(episodesHeight.dp).fillMaxWidth()) { Box(Modifier.focusRequester(episodes).focusable().height(150.dp)) }
            Box(Modifier.tvSection(a, "besetzung").height(400.dp).fillMaxWidth()) { Box(Modifier.focusRequester(cast).focusable().height(150.dp)) }
        }
    }
    private fun go(r: FocusRequester) { rule.runOnIdle { r.requestFocus() }; rule.waitForIdle() }

    @Test fun downToEpisodesInViewDoesNotScroll() {
        page(headerHeight = 320)
        go(header); go(episodes)
        assertEquals(0, page.scroll.value)
        // Going on scrolls, and back in the header the whole header stands again.
        go(cast)
        assertTrue(page.scroll.value > 0)
        go(header)
        assertEquals(0, page.scroll.value)
    }

    @Test fun episodesCutAtTheEdgeScrollOnlyAsFarAsNeeded() {
        page(headerHeight = 400)
        go(header); go(episodes)
        // 400 + 200 against 540 dp: 60 dp at 2 px each.
        assertEquals(120, page.scroll.value)
    }

    /** F-309: the server is gone, the message with its button is taller than the episodes were, and the focus is already in the section. */
    @Test fun aSectionThatGrowsUnderTheFocusIsClearedAgain() {
        page(headerHeight = 320)
        go(header); go(episodes)
        assertEquals(0, page.scroll.value)
        rule.runOnIdle { episodesHeight = 280 }; rule.waitForIdle()
        // 320 + 280 against 540 dp: 60 dp at 2 px each.
        assertEquals(120, page.scroll.value)
    }

    @Test fun theMenuOpensOnTheCurrentSeasonAndTakesTheChoice() {
        var chosen by mutableStateOf("s2")
        rule.setContent {
            Box(Modifier.padding(60.dp).testTag("page")) {
                TvCapsuleWithPanel("Auswahl", null, listOf(Choice("s1", "Staffel 1"), Choice("s2", "Staffel 2"), Choice("s3", "Staffel 3")), chosen,
                                   seasonTitle = true, capsule = header) { chosen = it }
            }
        }
        go(header)
        rule.onNode(isFocused()).performKeyInput { pressKey(Key.DirectionCenter) }
        try { rule.waitUntil(3_000) { rule.onAllNodes(hasText("Staffel 2") and isFocused()).fetchSemanticsNodes().isNotEmpty() } }
        catch (e: Throwable) {
            // What is on screen instead: no menu at all, or a menu without the focus.
            val roots = rule.onAllNodes(isRoot())
            throw AssertionError("the menu did not open on Staffel 2:\n" + (0 until roots.fetchSemanticsNodes().size).joinToString("\n--\n") { roots[it].printToString() }, e)
        }
        rule.onNode(hasText("Staffel 2") and isFocused()).performKeyInput { pressKey(Key.DirectionDown) }
        rule.waitForIdle()
        rule.onNode(hasText("Staffel 3") and isFocused()).performKeyInput { pressKey(Key.DirectionCenter) }
        rule.waitForIdle()
        assertEquals("s3", chosen)
        // Back on the season title, the menu is gone.
        rule.onNode(hasText("Auswahl") and isFocused()).assertIsFocused()
    }
}
