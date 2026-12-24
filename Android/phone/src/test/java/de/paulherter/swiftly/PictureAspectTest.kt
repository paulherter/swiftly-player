package de.paulherter.swiftly

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class PictureAspectTest {
    @Test fun aChannelKeepsItsOwnShape() {
        // The same 720 x 576 picture as 4:3 and as 16:9, told apart by the pixel's shape alone.
        assertEquals(4f / 3f, pictureAspect(720, 576, 16f / 15f)!!, 0.001f)
        assertEquals(16f / 9f, pictureAspect(720, 576, 64f / 45f)!!, 0.001f)
        assertEquals(16f / 9f, pictureAspect(1920, 1080, 1f)!!, 0.001f)
    }

    @Test fun noPictureNoShape() {
        assertNull(pictureAspect(0, 0, 1f))
        assertNull(pictureAspect(720, 0, 1f))
        assertEquals(1.25f, pictureAspect(720, 576, 0f)!!, 0.001f)
    }
}
