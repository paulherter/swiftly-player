package de.paulherter.swiftly.design

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.PixelMap
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.graphics.toPixelMap
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.test.captureToImage
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.unit.dp
import de.paulherter.swiftly.design.parts.SwiftlyRemoteState
import de.paulherter.swiftly.design.parts.SwiftlyTimeSlider
import de.paulherter.swiftly.design.parts.SwiftlyTimeSliderMode
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/** Where intro and outro begin the bar has real gaps: the film shows in them, over the track, the played, the buffered and the marked part. */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [34], qualifiers = "w412dp-h915dp-port-night-420dpi")
class TimeSliderGapsTest {
    @get:Rule val rule = createComposeRule()
    private val film = Color(0xFF2060C0)

    private fun bar(mode: SwiftlyTimeSliderMode, remote: SwiftlyRemoteState = SwiftlyRemoteState()): PixelMap {
        rule.setContent {
            Box(Modifier.size(400.dp, 44.dp).background(film).testTag("scene"), contentAlignment = Alignment.CenterStart) {
                SwiftlyTimeSlider(40.0, 100.0, mode, "", "", mask = { Box(Modifier.fillMaxSize().background(Color.White)) }, onCommit = {},
                    modifier = Modifier.width(400.dp), notches = listOf(0.2f, 0.5f, 0.7f, 0.9f), remote = remote)
            }
        }
        rule.waitForIdle()
        return rule.onNodeWithTag("scene").captureToImage().toPixelMap()
    }

    private fun PixelMap.at(share: Float) = this[(width * share).toInt(), height / 2].toArgb()

    @Test fun thePhonesBarIsOpenThere() {
        val image = bar(SwiftlyTimeSliderMode.Touch)
        for (spot in listOf(0.2f, 0.5f, 0.7f, 0.9f)) {
            assertEquals("gap at $spot", film.toArgb(), image.at(spot))
            assertNotEquals("bar beside $spot", film.toArgb(), image.at(spot + 0.02f))
        }
    }

    @Test fun theTelevisionsBarIsOpenOverBufferAndMarkToo() {
        val image = bar(SwiftlyTimeSliderMode.Remote, SwiftlyRemoteState(marker = 60.0, buffered = 80.0, focused = true))
        for (spot in listOf(0.2f, 0.5f, 0.7f, 0.9f)) {
            assertEquals("gap at $spot", film.toArgb(), image.at(spot))
            assertNotEquals("bar beside $spot", film.toArgb(), image.at(spot + 0.02f))
        }
    }
}
