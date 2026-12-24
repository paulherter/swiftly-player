package de.paulherter.swiftly

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveableStateHolder
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshots.Snapshot
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.toPixelMap
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.test.captureToImage
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.unit.dp
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/** #98: a page left while its tiles still faded in came back as bare ground and faded in once more, seen as a flicker on every change of area. */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [34], application = android.app.Application::class)
class RevealOnceTest {
    @get:Rule val rule = createComposeRule()

    @Test fun aPageLeftDuringItsFadeStandsWholeInTheFirstFrameWhenItComesBack() {
        var open by mutableStateOf(true)
        rule.mainClock.autoAdvance = false
        rule.setContent {
            // As the areas in `MainView`: the page leaves the composition, its saved state stays.
            val holder = rememberSaveableStateHolder()
            Box(Modifier.size(40.dp).background(Color.Black).testTag("area")) {
                if (open) holder.SaveableStateProvider("page") { Box(Modifier.size(40.dp).reveal().background(Color.White)) }
            }
        }
        repeat(2) { rule.mainClock.advanceTimeByFrame() }
        rule.runOnUiThread { open = false; Snapshot.sendApplyNotifications() }
        repeat(2) { rule.mainClock.advanceTimeByFrame() }
        rule.runOnUiThread { open = true; Snapshot.sendApplyNotifications() }
        rule.mainClock.advanceTimeByFrame()
        val image = rule.onNodeWithTag("area").captureToImage().toPixelMap()
        assertEquals(Color.White, image[image.width / 2, image.height / 2])
    }
}
