package de.paulherter.swiftly

import org.junit.Assert.assertTrue
import org.junit.Test

/** The token check of a page's 401 runs for every account that shows the 401, not once per start (a second account signed in after the first was revoked stayed on "Sign-in refused"). */
class RevokedCheckPerAccountTest {
    @Test fun aNewActiveAccountIsCheckedAgainAfterTheFirstWasSignedOff() {
        val app = revokedCheckDueFor
        assertTrue(app(null, "a"))
        assertTrue(app("a", "b"))
        assertTrue(!app("a", "a"))
        assertTrue(!app(null, ""))
    }
}
