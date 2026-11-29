package de.paulherter.swiftly

import org.junit.Assert.assertEquals
import org.junit.Test

class PageFailureCauseTest {
    @Test fun theHomeAnswersOwnCauseWinsOverTheCoresLastCall() {
        assertEquals("abgelehnt", pageFailureCause("abgelehnt", null))
        assertEquals("abgelehnt", pageFailureCause("abgelehnt", "server"))
        assertEquals("server", pageFailureCause(null, "server"))
        assertEquals(null, pageFailureCause(null, null))
    }

    @Test fun aRefusedHomeAnswerGetsTheSignInPageNotTheServerWording() {
        val cause = pageFailureCause(homeFailure("""{"zustand":"fehler","ausfall":"abgelehnt"}"""), null)
        assertEquals(PageFailure.Refused, PageFailure.of(cause))
        assertEquals(PageAction.SignInAgain, PageFailure.of(cause).primary)
    }
}
