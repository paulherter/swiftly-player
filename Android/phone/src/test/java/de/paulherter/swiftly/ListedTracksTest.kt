package de.paulherter.swiftly

import androidx.media3.common.C
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class ListedTracksTest {
    @Test fun soundIsListedEvenWhenTheDeviceCannotDecodeIt() {
        assertTrue(trackListed(C.TRACK_TYPE_AUDIO, false))
        assertTrue(trackListed(C.TRACK_TYPE_AUDIO, true))
    }

    @Test fun textIsListedOnlyWhenItCanBeShown() {
        assertTrue(trackListed(C.TRACK_TYPE_TEXT, true))
        assertFalse(trackListed(C.TRACK_TYPE_TEXT, false))
    }
}
