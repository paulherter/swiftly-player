package de.paulherter.swiftly.design

import de.paulherter.swiftly.design.parts.SwiftlyVeilCurve
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

/** The veil below the player's controls: same ends as before, darker than the buttons in the middle of the fade (as `SwiftlyVeilCurve` on Apple). */
class VeilCurveTest {
    @Test fun theEndsStayAndTheMiddleIsDarker() {
        assertEquals(0f, SwiftlyVeilCurve.veil(0f), 0f)
        assertEquals(1f, SwiftlyVeilCurve.veil(1f), 0f)
        assertEquals(1f, SwiftlyVeilCurve.veil(1.2f), 0f)
        assertEquals(0.75f, SwiftlyVeilCurve.veil(0.5f), 0.001f)
        var before = 0f
        for (i in 1..99) { val p = i / 100f; val v = SwiftlyVeilCurve.veil(p); assertTrue(v > p && v > before); before = v }
    }
}
