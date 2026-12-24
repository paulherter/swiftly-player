package de.paulherter.swiftly

import org.junit.Assert.assertEquals
import org.junit.Test

class PageFailureCauseTest {
    @Test fun aRefusedHomeAnswerGetsTheSignInPageNotTheServerWording() {
        val cause = homeFailure("""{"zustand":"fehler","ausfall":"abgelehnt"}""")
        assertEquals(PageFailure.Refused, PageFailure.of(cause))
        assertEquals(PageAction.SignInAgain, PageFailure.of(cause).primary)
    }
}
