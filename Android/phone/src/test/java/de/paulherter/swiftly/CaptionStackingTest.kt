package de.paulherter.swiftly

import android.content.Context
import android.widget.FrameLayout
import androidx.test.core.app.ApplicationProvider
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotSame
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/**
 * r12-r8: the captions stand in a host of their own that the player stacks above the controls' veil, not inside the video frame
 * (there the 42 % veil dimmed them: brightest pixel 148 of 255).
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class CaptionStackingTest {
    @Test fun theCaptionsLiveInTheirOwnHostNotInTheVideoFrame() {
        val context = ApplicationProvider.getApplicationContext<Context>()
        val engine = PlayerEngine(context, isTv = false)
        val video = FrameLayout(context); val captions = FrameLayout(context)
        engine.attach(video)
        engine.attachCaptions(captions)
        assertTrue(engine.captionsAttached())
        assertSame(captions, engine.captionLayer!!.parent.parent)
        // Nothing of the caption layer is a descendant of the video host.
        fun hasCaption(v: android.view.View): Boolean = v is CaptionLayer || (v is android.view.ViewGroup && (0 until v.childCount).any { hasCaption(v.getChildAt(it)) })
        assertFalse(hasCaption(video))
        assertTrue(hasCaption(captions))
    }

    /** A retry after a sound failure builds the player again with another sound output; the captions' host is still on screen. */
    @Test fun theCaptionsStayWhenTheSoundOutputChanges() {
        val context = ApplicationProvider.getApplicationContext<Context>()
        val engine = PlayerEngine(context, isTv = false)
        val video = FrameLayout(context); val captions = FrameLayout(context)
        engine.attach(video)
        engine.media3Configure("auto", dolbyVisionOff = false)
        engine.openMedia3("file:///does-not-exist.mkv", null, emptyList())
        engine.attachCaptions(captions)
        val before = engine.captionLayer
        engine.media3Configure("off", dolbyVisionOff = false)
        try {
            // The old player went, with the old layer.
            assertNotSame(before, engine.captionLayer)
            assertTrue(engine.captionsAttached())
            assertSame(captions, engine.captionLayer!!.parent.parent)
            assertEquals(1, captions.childCount)
        } finally {
            engine.media3Down()
        }
    }
}
