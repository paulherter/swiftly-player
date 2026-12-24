package de.paulherter.swiftly

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshots.Snapshot
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.test.getUnclippedBoundsInRoot
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.unit.dp
import de.paulherter.swiftly.design.SwiftlyFold
import de.paulherter.swiftly.design.parts.RunPlayerBackdrop
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/** F-101: the film goes on behind a player sheet, and the folded card "Erweitert" opens with a movement. */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [34], application = android.app.Application::class)
class PlayerSheetPictureTest {
    @get:Rule val rule = createComposeRule()

    private fun set(change: () -> Unit) = rule.runOnUiThread { change(); Snapshot.sendApplyNotifications() }

    @Test fun thePictureRunsWhileTheSheetIsOpenAndTheFilmPlays() {
        val picture = mutableStateOf<ImageBitmap?>(null)
        val asked = mutableListOf<Boolean>()
        var open by mutableStateOf(true)
        var playing = true
        var fails = false
        rule.mainClock.autoAdvance = false
        rule.setContent {
            RunPlayerBackdrop(open, picture, { playing }) { first -> asked += first; if (fails) null else ImageBitmap(2, 2) }
        }
        rule.mainClock.advanceTimeBy(100)
        assertEquals("one copy at once, none during the opening movement", listOf(true), asked)
        val first = picture.value
        assertNotNull(first)
        rule.mainClock.advanceTimeBy(1500)
        assertTrue("copies follow one after the other: ${asked.size}", asked.size > 5)
        assertTrue("later ones may be dark", asked.drop(1).none { it })
        assertTrue(picture.value !== first)
        // A copy that fails keeps the last one.
        fails = true
        val kept = picture.value
        rule.mainClock.advanceTimeBy(500)
        assertSame(kept, picture.value)
        // A film that stands is not copied.
        fails = false; playing = false
        rule.mainClock.advanceTimeBy(200)
        val still = asked.size
        rule.mainClock.advanceTimeBy(1000)
        assertEquals(still, asked.size)
        // Closed: the last copy stays for the fade, then it is gone and no more are taken.
        playing = true
        set { open = false }
        rule.mainClock.advanceTimeBy(300)
        assertNotNull(picture.value)
        rule.mainClock.advanceTimeBy(1000)
        assertNull(picture.value)
        val closed = asked.size
        rule.mainClock.advanceTimeBy(1000)
        assertEquals(closed, asked.size)
    }

    /** A paused film in a dark scene gives no readable copy: one more try, then none until it plays. */
    @Test fun aStandingDarkPictureIsNotAskedForAgainAndAgain() {
        val picture = mutableStateOf<ImageBitmap?>(null)
        var asked = 0
        var playing = false
        rule.mainClock.autoAdvance = false
        rule.setContent { RunPlayerBackdrop(true, picture, { playing }) { asked++; null } }
        rule.mainClock.advanceTimeBy(5000)
        assertEquals(2, asked)
        playing = true
        rule.mainClock.advanceTimeBy(2000)
        assertTrue("it plays, so it is asked for again: $asked", asked > 3)
    }

    @Test fun theFoldGrowsAndShrinksInsteadOfCutting() {
        var open by mutableStateOf(false)
        rule.mainClock.autoAdvance = false
        rule.setContent {
            Column(Modifier.testTag("card")) {
                Box(Modifier.size(100.dp, 40.dp))
                SwiftlyFold(open) { Box(Modifier.size(100.dp, 80.dp)) }
            }
        }
        fun height() = rule.onNodeWithTag("card").getUnclippedBoundsInRoot().let { (it.bottom - it.top).value }
        fun heights(): List<Float> = List(90) { rule.mainClock.advanceTimeByFrame(); height() }
        assertEquals(40f, height(), 0.5f)
        set { open = true }
        val opening = heights()
        assertTrue("it passes through the middle", opening.any { it > 50f && it < 110f })
        assertEquals(120f, opening.last(), 0.5f)
        set { open = false }
        val closing = heights()
        assertTrue("and back", closing.any { it > 50f && it < 110f })
        assertEquals(40f, closing.last(), 0.5f)
    }
}
