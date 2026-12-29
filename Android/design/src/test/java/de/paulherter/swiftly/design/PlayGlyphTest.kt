package de.paulherter.swiftly.design

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.LocalContentColor
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.PixelMap
import androidx.compose.ui.graphics.toPixelMap
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.test.captureToImage
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.unit.dp
import de.paulherter.swiftly.design.parts.SwiftlyPartsTheme
import de.paulherter.swiftly.design.parts.SwiftlyPlayGlyph
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/** The play button's icon: the app's own one with round corners, as tall as before and filling its frame edge to edge. */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [34], qualifiers = "w412dp-h915dp-port-night-xxxhdpi")
class PlayGlyphTest {
    @get:Rule val rule = createComposeRule()

    private val edge = 5 * 4 // 5 dp of air at density 4
    private val tall = (SwiftlyPartsTheme.playGlyph * 4).toInt()

    private fun shot(): PixelMap {
        rule.setContent {
            Box(Modifier.background(Color.White).testTag("scene").padding(5.dp)) {
                CompositionLocalProvider(LocalContentColor provides Color.Black) { SwiftlyPlayGlyph() }
            }
        }
        rule.waitForIdle()
        return rule.onNodeWithTag("scene").captureToImage().toPixelMap()
    }

    private fun PixelMap.ink(x: Int, y: Int) = this[x, y].red < 0.5f

    @Test fun drawnEdgesAreTheFrame() {
        val m = shot()
        val xs = (0 until m.width).filter { x -> (0 until m.height).any { m.ink(x, it) } }
        val ys = (0 until m.height).filter { y -> (0 until m.width).any { m.ink(it, y) } }
        assertEquals("top", edge.toFloat(), ys.first().toFloat(), 1.5f)
        assertEquals("height", tall.toFloat(), (ys.last() - ys.first() + 1).toFloat(), 1.5f)
        assertEquals("left", edge.toFloat(), xs.first().toFloat(), 1.5f)
        assertEquals("right", (m.width - edge).toFloat(), (xs.last() + 1).toFloat(), 1.5f)
    }

    @Test fun cornersAreRound() {
        val m = shot()
        // Rows without ink above and below the leftmost drawn column. By the icon's curve about 6 px here; the old triangle with its
        // 1 dp corners leaves about 2, a sharp one less than 1.
        val left = (0 until m.width).first { x -> (0 until m.height).any { m.ink(x, it) } }
        val ys = (0 until m.height).filter { y -> (0 until m.width).any { m.ink(it, y) } }
        val column = (0 until m.height).filter { m.ink(left, it) }
        val above = column.first() - ys.first()
        val below = ys.last() - column.last()
        assertTrue("top left: $above px free", above >= 4)
        assertTrue("bottom left: $below px free", below >= 4)
        assertTrue("middle", m.ink(left, (ys.first() + ys.last()) / 2))
    }
}
