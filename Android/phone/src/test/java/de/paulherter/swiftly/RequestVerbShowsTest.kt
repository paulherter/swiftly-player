package de.paulherter.swiftly

import de.paulherter.swiftly.rustcore.BadgeKind
import de.paulherter.swiftly.rustcore.ListLoad
import de.paulherter.swiftly.rustcore.RowWork
import de.paulherter.swiftly.rustcore.SeerrAdminScreenInterface
import de.paulherter.swiftly.rustcore.SeerrBadge
import de.paulherter.swiftly.rustcore.SeerrRequestDetail
import de.paulherter.swiftly.rustcore.SeerrRequestRow
import de.paulherter.swiftly.rustcore.SeerrRequestsInfo
import de.paulherter.swiftly.shared.translated
import java.lang.reflect.Proxy
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.delay
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Test

/** F-441: an opened request did not show that "Zurückziehen" was on its way, took a second press, and read the card once more before it closed. */
class RequestVerbShowsTest {
    private fun row(id: Long, work: RowWork = RowWork.IDLE) = SeerrRequestRow(
        id = id, art = "movie", tmdb = id, mediaId = null, title = "Titel $id", year = null, poster = null,
        badge = SeerrBadge(BadgeKind.WAITS, "", "", null, ""), requestedBy = null, detail = null,
        canWithdraw = true, canApprove = true, canDecline = true, canRetry = false, work = work, workText = null)

    private fun list(vararg rows: SeerrRequestRow) = SeerrRequestsInfo(version = 1uL, load = ListLoad.IDLE, pills = emptyList(), rows = rows.toList(),
        quotaSummary = null, error = null)

    private val nothingElse = Proxy.newProxyInstance(javaClass.classLoader, arrayOf(SeerrAdminScreenInterface::class.java)) { _, method, _ ->
        error("not asked for: ${method.name}")
    } as SeerrAdminScreenInterface

    /** Seerr: a verb is answered only once [answer] is given. */
    private inner class Slow : SeerrAdminScreenInterface by nothingElse {
        val answer = CompletableDeferred<Unit>()
        @Volatile var verbs = 0
        @Volatile var reads = 0
        private suspend fun verb(): SeerrRequestsInfo { verbs++; answer.await(); return list() }
        override suspend fun withdraw(id: Long) = verb()
        override suspend fun approve(id: Long) = verb()
        override suspend fun requestDetail(id: Long): SeerrRequestDetail? { reads++; return SeerrRequestDetail(row(id), emptyList()) }
    }

    private suspend fun until(holds: () -> Boolean) = withTimeout(5_000) { while (!holds()) delay(5) }

    @Test fun aWithdrawalShowsAtOnceRunsOnceAndClosesWithoutAnotherRead() = runBlocking {
        val seerr = Slow(); val model = RequestDetailModel(this, 7) { seerr }
        model.load(); until { model.settled }
        var left = 0
        model.withdraw { left++ }
        assertEquals(RowWork.WORKING, model.detail?.row?.work)
        assertEquals(translated("Wird zurückgezogen…"), model.detail?.row?.workText)
        model.withdraw { left++ }
        model.approve()
        until { seerr.verbs > 0 }; delay(50)
        assertEquals("left before Seerr answered", 0, left)
        seerr.answer.complete(Unit)
        until { left > 0 }; delay(50)
        assertEquals("verbs", 1, seerr.verbs)
        assertEquals("closed", 1, left)
        assertEquals("reads", 1, seerr.reads)
    }

    @Test fun anApprovalShowsAtOnceAndReadsTheCardAgain() = runBlocking {
        val seerr = Slow(); val model = RequestDetailModel(this, 7) { seerr }
        model.load(); until { model.settled }
        model.approve()
        assertEquals(translated("Wird freigegeben…"), model.detail?.row?.workText)
        seerr.answer.complete(Unit)
        until { model.detail?.row?.work == RowWork.IDLE }
        assertEquals("reads", 2, seerr.reads)
    }

    @Test fun withoutSeerrTheCardIsAsBefore() = runBlocking {
        val model = RequestDetailModel(this, 7) { null }
        model.detail = SeerrRequestDetail(row(7), emptyList())
        var left = false
        model.withdraw { left = true }
        until { model.detail?.row?.work == RowWork.IDLE }
        assertFalse(left)
    }

    @Test fun theRowInMyRequestsSaysItToo() {
        val shown = withdrawing(list(row(1), row(2)), 2, "läuft")!!
        assertEquals(listOf(RowWork.IDLE, RowWork.WORKING), shown.rows.map { it.work })
        assertEquals("läuft", shown.rows[1].workText)
        assertNull("a second press", withdrawing(shown, 2, "läuft"))
    }
}
