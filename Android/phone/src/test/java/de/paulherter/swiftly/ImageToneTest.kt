package de.paulherter.swiftly

import androidx.test.core.app.ApplicationProvider
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** A page lost its glow for good when its picture failed to load once: "no hue" was remembered for a picture nobody had read. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class ImageToneTest {
    @Test fun aPictureThatDidNotLoadIsNotRemembered() {
        val image = "file:///not/there/poster.jpg"
        val tones = runBlocking { ImageTone.tones(ApplicationProvider.getApplicationContext(), image) }
        assertEquals(emptyList<Double>(), tones)
        assertNull(ImageTone.remembered(image))
    }
}
