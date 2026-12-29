package de.paulherter.swiftly.support

import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** The launcher icon changes only once the app has been left: changing it closes the app's task (seen on a Pixel). */
class IconSwitchMomentTest {
    private val moment = IconSwitchMoment()

    @Test fun neverWhileTheAppStands() {
        assertFalse("before the first activity", moment.free)
        moment.onStarted()
        assertFalse(moment.free)
        moment.onStarted()      // the player over the main page
        moment.onStopped(turning = false, screenOn = true)
        assertFalse("one of two still stands", moment.free)
    }

    @Test fun onceTheUserHasLeft() {
        moment.onStarted()
        moment.onStopped(turning = false, screenOn = true)
        assertTrue(moment.free)
        moment.onStarted()
        assertFalse("back in front", moment.free)
    }

    @Test fun notWhenTheScreenGoesOffOrThePageIsRebuilt() {
        moment.onStarted()
        moment.onStopped(turning = false, screenOn = false)
        assertFalse(moment.free)
        moment.onStarted()
        moment.onStopped(turning = true, screenOn = true)
        assertFalse(moment.free)
    }

    @Test fun notWhenTheAppSentTheUserAway() {
        moment.onStarted()
        moment.onSentAway()
        moment.onStopped(turning = false, screenOn = true)
        assertFalse("they come back with Back", moment.free)
        moment.onStarted()
        moment.onStopped(turning = false, screenOn = true)
        assertTrue("the next time they leave themselves", moment.free)
    }
}
