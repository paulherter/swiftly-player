package de.paulherter.swiftly.design

import android.content.Context
import android.content.res.Configuration
import androidx.compose.ui.unit.Density
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config

/** A fixed text keeps its size at every system text size, also where the system enlarges big text less (Android 14 on; seen on a Pixel at 1.15). */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class FixedTypeTest {
    private fun density(scale: Float): Density {
        val context: Context = RuntimeEnvironment.getApplication()
        return Density(context.createConfigurationContext(Configuration(context.resources.configuration).apply { fontScale = scale }))
    }

    @Test fun thePageTitleIsAsTallAsOnTheIPhone() {
        for (scale in listOf(1f, 1.15f, 1.3f, 1.5f, 2f)) for (token in listOf(SwiftlyTokens.TypeScale.titleTab, SwiftlyTokens.TypeScale.captionDefault)) {
            val d = density(scale)
            val style = SwiftlyType.style(token, fixed = true, density = d)
            assertEquals("size at $scale", token.size, with(d) { style.fontSize.toDp().value }, 0.1f)
            assertEquals("line at $scale", token.lineHeight, with(d) { style.lineHeight.toDp().value }, 0.1f)
        }
    }

    @Test fun growingTextStillGrows() {
        val d = density(1.3f)
        val token = SwiftlyTokens.TypeScale.captionDefault
        assertTrue(with(d) { SwiftlyType.style(token, density = d).fontSize.toDp().value } > token.size)
    }
}
