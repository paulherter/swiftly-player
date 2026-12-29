package de.paulherter.swiftly

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.size
import androidx.compose.ui.Modifier
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.unit.dp
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** The landscape guide crashed ("Padding must be non-negative") while its window began in the running minute. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class LiveNowLineTest {
    @get:Rule val rule = createComposeRule()

    @Test fun theLineStandsInTheWindowsFirstMinute() {
        rule.setContent { Box(Modifier.size(400.dp, 60.dp)) { NowLine(0) } }
        rule.waitForIdle()
    }
}
