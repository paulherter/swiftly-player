package de.paulherter.swiftly.design

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.unit.dp
import de.paulherter.swiftly.design.parts.SwiftlySettingGroup
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/** A settings group whose last row goes while it is on screen: signing the last account out closed the app (24.12.). */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [34], qualifiers = "w411dp-h914dp-xxhdpi")
class EmptyGroupTest {
    @get:Rule val rule = createComposeRule()

    @Test fun theLastRowMayGo() {
        var rows by mutableStateOf(1)
        var height = -1
        rule.setContent {
            Column {
                SwiftlySettingGroup(Modifier.onSizeChanged { height = it.height }, top = 0.dp) {
                    repeat(rows) { Box(Modifier.fillMaxWidth().height(50.dp)) }
                }
            }
        }
        rule.waitForIdle()
        assertTrue("one row: $height", height > 0)
        rows = 0
        rule.waitForIdle()
        assertEquals(0, height)
    }
}
