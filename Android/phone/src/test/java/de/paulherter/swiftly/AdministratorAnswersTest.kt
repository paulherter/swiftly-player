package de.paulherter.swiftly

import java.io.IOException
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Test

/** A server that does not answer has not said that the account is no administrator: "Verwaltung" stays and the question is asked again. */
class AdministratorAnswersTest {
    private val answers = AdministratorAnswers(firstWaitMs = 1, lastWaitMs = 2)
    private suspend fun ask(key: String, answer: Boolean?) = answers.ask(key) { answer ?: throw IOException("away") }

    @Test fun withoutAnAnswerTheLastOneStands() = runBlocking {
        assertEquals("never answered", null, ask("anna", null))
        assertEquals(true, ask("anna", true))
        assertEquals(true, ask("anna", null))
        assertEquals("another account", null, ask("ben", null))
        assertEquals("a real no counts", false, ask("anna", false))
        assertEquals(false, ask("anna", null))
    }

    @Test fun anOpenQuestionIsAskedAgainUntilItIsAnswered() = runBlocking {
        val coming = ArrayDeque(listOf(null, null, true))
        ask("anna", null)
        answers.askAgain("anna", { true }) { ask("anna", coming.removeFirst()) }
        assertEquals("three more times, then never again", 0, coming.size)
        assertEquals(true, answers.last("anna"))
        answers.askAgain("anna", { true }) { error("answered already") }
        ask("ben", null)
        answers.askAgain("ben", { false }) { error("the page is gone") }
    }

    /** The Seerr form of an administrator whose server was away when it opened: it opens again with the address field. */
    @Test fun theSeerrFormOpensAgainForAnAdministrator() = runBlocking {
        val coming = ArrayDeque(listOf(null, true))
        var openedForAdmin = ask("anna", null) ?: false
        var opened = 1
        answers.askAgain("anna", { true }) {
            if (seerrOpensAgain(ask("anna", coming.removeFirst()), openedForAdmin, busy = false)) { opened++; openedForAdmin = true }
        }
        assertEquals("once, with the answer", 2, opened)
        assertEquals("nothing is known yet", false, seerrOpensAgain(null, openedForAdmin = false, busy = false))
        assertEquals("a real no", false, seerrOpensAgain(false, openedForAdmin = false, busy = false))
        assertEquals("open for one already", false, seerrOpensAgain(true, openedForAdmin = true, busy = false))
        assertEquals("not while somebody signs in", false, seerrOpensAgain(true, openedForAdmin = false, busy = true))
    }

    @Test fun theLastEntryStaysWhileNobodyKnows() {
        assertEquals("admin", AdministratorAnswers.shown(null, fresh = "mine", last = "admin"))
        assertEquals("mine", AdministratorAnswers.shown(null, fresh = "mine", last = null))
        assertEquals("mine", AdministratorAnswers.shown(false, fresh = "mine", last = "admin"))
        assertEquals(null, AdministratorAnswers.shown(false, fresh = null, last = "admin"))
    }
}
