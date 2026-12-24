package de.paulherter.swiftly

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshots.Snapshot
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.test.getUnclippedBoundsInRoot
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.unit.DpRect
import androidx.compose.ui.unit.dp
import de.paulherter.swiftly.design.parts.SwiftlyPlayerTransport
import de.paulherter.swiftly.design.parts.SwiftlyPlayerTransportLabels
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/**
 * 22.12.: "Verbindung unterbrochen" lay under the play button and could not be read. As on the iPhone (`holdLayer` in
 * `Sources/iOS/PlayerScreen.swift`) the loader stands in place of play/pause, and the message, which only comes after eight seconds,
 * stands clear of every button.
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34], application = android.app.Application::class, qualifiers = "w800dp-h360dp-land-xhdpi")
class PlayerHoldTest {
    @get:Rule val rule = createComposeRule()

    private val below = 90.dp // timeline and pills

    private fun page(narrow: Boolean) = rule.setContent {
        Box(Modifier.fillMaxSize()) {
            PlayerHoldLayer(PlayerHold.HINT, below)
            SwiftlyPlayerTransport(compact = narrow, running = false, backSymbol = "zurueck", backSeconds = 10, forwardSymbol = "vor",
                forwardSeconds = 10, tickBack = 0, tickForward = 0, labels = SwiftlyPlayerTransportLabels("a", "b", "c", "d"),
                icon = { _, _ -> }, onBack = {}, onToggle = {}, onForward = {}, modifier = Modifier.align(Alignment.Center), waiting = true)
        }
    }

    private fun bounds(tag: String) = rule.onNodeWithTag(tag, useUnmergedTree = true).getUnclippedBoundsInRoot()
    private fun meet(a: DpRect, b: DpRect) = a.left < b.right && b.left < a.right && a.top < b.bottom && b.top < a.bottom

    private fun messageIsClear(height: Int) {
        val hint = bounds("player-hold-hint")
        for (button in listOf("control-zurueck", "control-play.fill", "control-vor", "player-hold-loader"))
            assertFalse("$button ${bounds(button)} and the message $hint", meet(hint, bounds(button)))
        assertTrue("$hint reaches into the timeline", hint.bottom <= height.dp - below)
        assertTrue("$hint reaches into the title row", hint.top >= 52.dp)
        val loader = bounds("player-hold-loader"); val play = bounds("control-play.fill")
        assertEquals("the loader stands where play stood", (play.top + play.bottom).value / 2, (loader.top + loader.bottom).value / 2, 0.6f)
    }

    @Test fun theMessageIsClearOfEveryButtonInLandscape() { page(narrow = false); messageIsClear(360) }

    @Test @Config(qualifiers = "w360dp-h800dp-port-xhdpi")
    fun andUpright() { page(narrow = true); messageIsClear(800) }

    @Test @Config(qualifiers = "w1280dp-h800dp-land-xhdpi")
    fun andOnATablet() { page(narrow = false); messageIsClear(800) }

    @Test fun theLoaderComesAfterAMomentAndTheMessageOnlyAfterEightSeconds() {
        var waits by mutableStateOf(true)
        var hold = PlayerHold.NOTHING
        rule.mainClock.autoAdvance = false
        rule.setContent { hold = rememberPlayerHold(waits, mayHint = true) }
        rule.mainClock.advanceTimeBy(300); assertEquals(PlayerHold.NOTHING, hold)
        rule.mainClock.advanceTimeBy(300); assertEquals(PlayerHold.LOADER, hold)
        rule.mainClock.advanceTimeBy(7_000); assertEquals(PlayerHold.LOADER, hold)
        rule.mainClock.advanceTimeBy(1_000); assertEquals(PlayerHold.HINT, hold)
        waits = false
        // Written outside the composition: with the clock held, advanceTimeBy alone does not tell the recomposer. This moves no time.
        Snapshot.sendApplyNotifications()
        rule.mainClock.advanceTimeBy(100); assertEquals(PlayerHold.NOTHING, hold)
    }

    @Test fun whenThePlayerWaits() {
        fun waits(pictureUp: Boolean = true, live: Boolean = false, small: Boolean = false, card: Boolean = false,
                  restoring: Boolean = false, switches: Boolean = false, running: Boolean = true, buffers: Boolean = false) =
            playerWaits(pictureUp, live, small, card, restoring, switches, running, buffers)
        assertTrue(waits(restoring = true, running = false))
        assertTrue(waits(switches = true))
        assertTrue(waits(buffers = true))
        assertFalse("paused on purpose", waits(buffers = true, running = false))
        assertFalse(waits())
        // The start veil has its own loader, a live channel its own page, and the switch's card covers the picture.
        assertFalse(waits(pictureUp = false, restoring = true))
        assertFalse(waits(live = true, restoring = true))
        assertFalse(waits(small = true, restoring = true))
        assertFalse(waits(card = true, switches = true))
    }
}
