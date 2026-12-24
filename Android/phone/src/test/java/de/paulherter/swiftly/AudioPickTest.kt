package de.paulherter.swiftly

import org.junit.Assert.assertEquals
import org.junit.Test

class AudioPickTest {
    @Test fun decodableTrackIsSelectedInThePlayer() {
        assertEquals(AudioPick.Direct(200), audioPick(3, 200, decodable = true))
    }

    @Test fun trackTheDeviceCannotDecodeReloadsWithThatServerIndex() {
        assertEquals(AudioPick.Reload(3), audioPick(3, 200, decodable = false))
    }

    @Test fun trackTheListDoesNotHoldReloadsToo() {
        assertEquals(AudioPick.Reload(5), audioPick(5, -1, decodable = true))
    }
}
