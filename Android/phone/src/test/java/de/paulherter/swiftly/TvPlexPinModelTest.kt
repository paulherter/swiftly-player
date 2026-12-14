package de.paulherter.swiftly

import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** The TV Plex PIN page types into the core's login flow: the digits reach it, a wrong PIN stays visible until the shake is over, a right one moves on. */
class TvPlexPinModelTest {
    private val profile = PlexProfile("p1", "Mara", null, true)

    private fun model(answer: (String) -> String): PlexSignInModel {
        val unsafe = Class.forName("sun.misc.Unsafe").getDeclaredField("theUnsafe").apply { isAccessible = true }.get(null)
        val app = unsafe.javaClass.getMethod("allocateInstance", Class::class.java).invoke(unsafe, SwiftlyApplication::class.java) as SwiftlyApplication
        val m = PlexSignInModel(app, CoroutineScope(Dispatchers.Unconfined), true, {}, {})
        m.lastProfiles = listOf(profile)
        m.pinCheck = { _, digits -> answer(digits) }
        m.pickProfile(profile)
        return m
    }

    @Test fun theIdleLineShowsWithEmptyBoxes() {
        val m = model { """{"step":"pinWrong"}""" }
        assertTrue(m.step is PlexStep.Pin)
        assertTrue(m.pinHint.isNotEmpty())
        assertFalse(m.pinWrong)
    }

    @Test fun aWrongPinShowsTheErrorUntilTheShakeIsOverThenClearsAndTheNextTryWorks() {
        val m = model { if (it == "1234") """{"step":"servers","servers":[]}""" else """{"step":"pinWrong"}""" }
        val idle = m.pinHint
        "0000".indices.forEach { m.pinTyped(profile, "0000".take(it + 1)) }
        assertTrue("wrong flag stays", m.pinWrong)
        assertFalse(m.pinChecking)
        assertEquals(1, m.pinShake)
        assertTrue(m.pinHint.isNotEmpty() && m.pinHint != idle)
        m.pinSettled(profile)
        assertFalse(m.pinWrong)
        assertEquals(idle, m.pinHint)
        "1234".indices.forEach { m.pinTyped(profile, "1234".take(it + 1)) }
        assertTrue(m.step is PlexStep.Servers)
    }
}
