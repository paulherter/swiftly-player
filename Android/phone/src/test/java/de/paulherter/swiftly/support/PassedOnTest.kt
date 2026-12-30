package de.paulherter.swiftly.support

import android.content.Context
import android.net.Uri
import android.os.Bundle
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config
import org.robolectric.shadows.ShadowBinder

/** The note for Swiftly Music: what stands in it, how long it counts, and that nobody else gets it. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34], application = android.app.Application::class)
class PassedOnTest {
    private val now = 1_798_380_000L
    private val day = 86_400L
    private val context: Context get() = RuntimeEnvironment.getApplication()

    @Before fun aNoteIsThere() {
        context.getSharedPreferences("swiftly-passedon", Context.MODE_PRIVATE).edit().putString("support", "{\"v\":1}").commit()
    }

    @Test fun theNoteHoldsExactlyWhatWasAgreed() {
        val life = JSONObject(PassedOn.note(true, "lifetime", null, "[\"winter\"]", "{\"look\":\"winter\"}", now))
        assertEquals(setOf("v", "supporter", "plan", "until", "owned", "selection", "written"), life.keys().asSequence().toSet())
        assertEquals(1, life.getInt("v"))
        assertTrue(life.getBoolean("supporter"))
        assertEquals("lifetime", life.getString("plan"))
        assertTrue(life.isNull("until"))
        assertEquals("[\"winter\"]", life.getJSONArray("owned").toString())
        assertEquals("winter", life.getJSONObject("selection").getString("look"))
        assertEquals(now, life.getLong("written"))
        val none = JSONObject(PassedOn.note(false, "", null, null, null, now))
        assertFalse(none.getBoolean("supporter"))
        assertTrue(none.isNull("plan") && none.isNull("until") && none.isNull("selection"))
        assertEquals(0, none.getJSONArray("owned").length())
    }

    @Test fun brokenRecordsStillMakeANote() {
        val note = JSONObject(PassedOn.note(true, "monthly", now, "no list", "no look", now))
        assertEquals(0, note.getJSONArray("owned").length())
        assertTrue(note.isNull("selection"))
    }

    @Test fun aYearlyPlanIsNamedAndEndsByItself() {
        val end = PassedOn.untilAfterPlay(now)
        assertEquals(end, PassedOn.until(true, "yearly", confirmed = true, end = end, old = null, now = now))
        assertEquals(end, PassedOn.until(true, "yearly", confirmed = false, end = null, old = end, now = now + 60 * day))
        val note = JSONObject(PassedOn.note(true, "yearly", end, null, null, now))
        assertEquals("yearly", note.getString("plan"))
        assertEquals(end, note.getLong("until"))
    }

    @Test fun aMonthlyPlanEndsByItself() {
        val end = PassedOn.untilAfterPlay(now)
        assertEquals(now + 41 * day, end)
        assertEquals(end, PassedOn.until(true, "monthly", confirmed = true, end = end, old = null, now = now))
        // A month without an answer: the end stays where it was.
        assertEquals(end, PassedOn.until(true, "monthly", confirmed = false, end = null, old = end, now = now + 30 * day))
        assertEquals(end, PassedOn.until(true, "monthly", confirmed = false, end = null, old = end, now = now + 60 * day))
        assertEquals(now + 10 * day, PassedOn.until(true, "monthly", confirmed = true, end = null, old = null, now = now))
        assertNull(PassedOn.until(true, "lifetime", confirmed = true, end = null, old = end, now = now))
        assertNull(PassedOn.until(false, "", confirmed = false, end = null, old = end, now = now))
    }

    @Test fun onlySwiftlyMusicWithOurSignatureReads() {
        val music = PassedOnReader.MUSIC
        assertTrue(PassedOnReader.mayRead(listOf(music)) { true })
        assertFalse("another signature", PassedOnReader.mayRead(listOf(music)) { false })
        assertFalse("another app", PassedOnReader.mayRead(listOf("de.fremd.app")) { true })
        assertFalse("shares its id", PassedOnReader.mayRead(listOf(music, "de.fremd.app")) { true })
        assertFalse("nobody", PassedOnReader.mayRead(emptyList()) { true })
        assertTrue(PassedOnReader.CERTIFICATES.isNotEmpty())
        for (c in PassedOnReader.CERTIFICATES) assertTrue(c, Regex("[0-9a-f]{64}").matches(c) && PassedOnReader.bytes(c).size == 32)
        assertEquals(listOf(0xdf.toByte(), 0x79.toByte()), PassedOnReader.bytes(PassedOnReader.CERTIFICATES[0]).take(2))
    }

    @Test fun musicFromPlayIsKnownAsSoonAsItsKeyIsEntered() {
        val direct = PassedOnReader.certificates("")
        assertEquals("an empty key never gets into the list", 1, direct.size)
        assertEquals(direct + "ab".repeat(32), PassedOnReader.certificates("ab".repeat(32)))
    }

    @Test fun aStrangerAndEveryOtherQuestionGetNothing() {
        val provider = Robolectric.setupContentProvider(PassedOnProvider::class.java, "de.paulherter.swiftly.passedon")
        val uri = Uri.parse("content://de.paulherter.swiftly.passedon")
        fun asks(name: String) { ShadowBinder.setCallingUid(12_345); shadowOf(context.packageManager).setPackagesForUid(12_345, name) }
        try {
            for (name in listOf("de.fremd.app", PassedOnReader.MUSIC)) { // the second one is not installed here, so it carries no signature of ours
                asks(name)
                assertNull(name, provider.call("support", null, null))
                assertNull(provider.call("anything", null, null))
                assertNull(provider.call("support", "x", null))
                assertNull(provider.call("support", null, Bundle()))
                assertNull(provider.query(uri, null, null, null, null))
                assertNull(provider.insert(uri, null))
                assertEquals(0, provider.update(uri, null, null, null) + provider.delete(uri, null, null))
                assertNull(provider.getType(uri))
            }
            assertEquals("{\"v\":1}", PassedOn.read(context))
        } finally { ShadowBinder.reset() }
    }
}
