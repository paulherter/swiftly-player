package de.paulherter.swiftly.design

import androidx.compose.ui.unit.dp
import de.paulherter.swiftly.design.parts.SwiftlyEdgeFade
import org.junit.Assert.assertEquals
import org.junit.Test

/** How far the top veil of a wide page hangs down: the same sum as on the iPad (`topLength` less `topCut` in Parts/EdgeBlur.swift). */
class VeilReachTest {
    /** What `SwiftlyEdgeBlur` itself takes off under a status bar shorter than the reference phone's. */
    private fun shortened(status: Float) = minOf(status + SwiftlyEdgeFade.extraReach.value - SwiftlyEdgeFade.referenceStatusBar.value, 0f)

    @Test fun theVeilEndsAsFarUnderTheOwnBarAsUnderThePhonesBar() {
        val own = 70f
        for (status in listOf(0f, 24f, 32f, 62f)) {
            val reach = SwiftlyEdgeFade.ownBarReach(status.dp, own.dp).value
            assertEquals("status $status", status + own - SwiftlyEdgeFade.referenceStatusBar.value, reach + shortened(status), 0.001f)
        }
    }

    @Test fun theHeadersOwnRowsMakeItLongerByTheirHeight() {
        val bare = SwiftlyEdgeFade.ownBarReach(24.dp, 70.dp).value
        assertEquals(bare + 90f, SwiftlyEdgeFade.ownBarReach(24.dp, 70.dp, rows = 90.dp).value, 0.001f)
    }
}
