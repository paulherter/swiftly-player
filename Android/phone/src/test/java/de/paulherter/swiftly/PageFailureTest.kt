package de.paulherter.swiftly

import de.paulherter.swiftly.shared.Glyph
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** r12-r8: a refused token on a page (the core says `abgelehnt: ...`) is not "Server ist abgetaucht". */
class PageFailureTest {
    @Test fun theCoresWordIsReadFromTheMessage() {
        assertEquals("abgelehnt", pageFailureWord("abgelehnt: NotAuthenticated"))
        assertEquals("offline", pageFailureWord("offline: Network { code: -1001 }"))
        assertNull(pageFailureWord("Http { status: 401 }"))
        assertNull(pageFailureWord(null))
    }

    /** Icon and sign-in button follow the state, not a word comparison at the call site. */
    @Test fun theStateDecidesIconAndSignIn() {
        assertEquals(PageFailure.Refused, PageFailure.of("abgelehnt"))
        assertEquals(PageFailure.Unreadable, PageFailure.of("unlesbar"))
        assertEquals(PageFailure.Server, PageFailure.of("server"))
        assertEquals(PageFailure.Offline, PageFailure.of(null))
        assertEquals(Glyph.Padlock, PageFailure.Refused.glyph)
        assertTrue(PageFailure.Refused.offersSignIn)
        assertEquals(PageAction.SignInAgain, PageFailure.Refused.primary)
        assertEquals(PageAction.Retry, PageFailure.Refused.quiet)
        PageFailure.entries.filter { it != PageFailure.Refused }.forEach {
            assertFalse(it.offersSignIn)
            assertEquals(PageAction.Retry, it.primary)
            assertNull(it.quiet)
            assertEquals(Glyph.WlanDisruption, it.glyph)
        }
    }
}

