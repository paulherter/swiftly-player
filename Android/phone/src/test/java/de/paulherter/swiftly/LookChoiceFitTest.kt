package de.paulherter.swiftly

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.size
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.layout.boundsInRoot
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.unit.dp
import de.paulherter.swiftly.design.parts.SwiftlyLookCard
import de.paulherter.swiftly.design.parts.SwiftlyLookMetric
import de.paulherter.swiftly.support.AppLook
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** A look in the strip, measured against `LookCard.swift` (`choice`): the ring is an overlay, it takes no room. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class LookChoiceFitTest {
    @get:Rule val rule = createComposeRule()

    @Test fun theLockHangsFourPointsPastTheTileAndTheTileStartsAtTheTop() {
        var column = Rect.Zero
        var tile = Rect.Zero
        var lock = Rect.Zero
        var px = 1f
        rule.setContent {
            px = androidx.compose.ui.platform.LocalDensity.current.density
            SwiftlyLookCard.Choice(
                "Neon", { Box(Modifier.size(SwiftlyLookMetric.choiceIcon.dp).onGloballyPositioned { tile = it.boundsInRoot() }) },
                chosen = false, locked = true, lockedNote = "",
                lockGlyph = { Box(Modifier.fillMaxSize().onGloballyPositioned { lock = it.boundsInRoot() }) },
                colors = AppLook.colors, onClick = {}, modifier = Modifier.onGloballyPositioned { column = it.boundsInRoot() },
            )
        }
        rule.waitForIdle()
        assertEquals("the tile's top", 0f, (tile.top - column.top) / px, 0.6f)
        val centre = SwiftlyLookMetric.lockDisc / 2 - SwiftlyLookMetric.lockOffset
        assertEquals("the lock's centre from the tile's right edge", centre, (tile.right - lock.center.x) / px, 0.6f)
        assertEquals("the lock's centre from the tile's bottom", centre, (tile.bottom - lock.center.y) / px, 0.6f)
    }
}
