package de.paulherter.swiftly.design

import de.paulherter.swiftly.design.parts.SwiftlyPictureFadeRules
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

/** The picture's dissolve (Picture.swift `reveal()`): 0.2 s, quick at the start and soft at the end. */
class PictureFadeTest {
    @Test fun startsAtNothingAndEndsWhole() {
        assertEquals(0f, SwiftlyPictureFadeRules.share(0f), 0.001f)
        assertEquals(1f, SwiftlyPictureFadeRules.share(0.2f), 0.001f)
        assertEquals(1f, SwiftlyPictureFadeRules.share(5f), 0.001f)
    }

    @Test fun easesOut() {
        assertEquals(0.2f, SwiftlyPictureFadeRules.seconds, 0.0001f)
        assertTrue(SwiftlyPictureFadeRules.share(0.05f) > 0.5f)
    }
}
