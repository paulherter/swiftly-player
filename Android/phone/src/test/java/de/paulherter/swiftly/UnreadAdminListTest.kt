package de.paulherter.swiftly

import de.paulherter.swiftly.rustcore.IssuePill
import de.paulherter.swiftly.rustcore.ListLoad
import de.paulherter.swiftly.rustcore.SeerrIssuePill
import de.paulherter.swiftly.rustcore.SeerrIssuesInfo
import de.paulherter.swiftly.rustcore.SeerrRequestsInfo
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * F-365: the management pages paint the last visit while the live read is on its way. On a slow Seerr a tap took the core's
 * still unread list over it: "Keine Meldungen", "Offen 0" beside "Meldungen 1" for seconds.
 */
class UnreadAdminListTest {
    private fun issues(load: ListLoad, count: Long) = SeerrIssuesInfo(version = 1uL, load = load,
        pills = listOf(SeerrIssuePill(pill = IssuePill.OPEN, title = "Offen", count = count, selected = true)), rows = emptyList(), error = null)

    private fun requests(load: ListLoad) = SeerrRequestsInfo(version = 1uL, load = load, pills = emptyList(), rows = emptyList(),
        quotaSummary = null, error = null)

    @Test fun aListNobodyReadYetIsNotAnEmptyOne() {
        assertTrue(unreadList(ListLoad.IDLE, 0))
        assertTrue(unreadList(ListLoad.LOADING, 0))
        assertFalse(unreadList(ListLoad.LOADING, 1))
        assertFalse(unreadList(ListLoad.EMPTY, 0))
        assertFalse(unreadList(ListLoad.OFFLINE, 0))
        assertFalse(unreadList(ListLoad.FAILED, 0))
    }

    @Test fun thePaintedReportsStayWhileTheLiveReadRuns() {
        val painted = issues(ListLoad.EMPTY, 1)
        assertSame(painted, shownIssues(painted, issues(ListLoad.LOADING, 0)))
        assertEquals(0L, shownIssues(painted, issues(ListLoad.EMPTY, 0)).pills.first().count)
        assertEquals(ListLoad.OFFLINE, shownIssues(painted, issues(ListLoad.OFFLINE, 0)).load)
    }

    @Test fun thePaintedQueueStaysWhileTheLiveReadRuns() {
        val painted = requests(ListLoad.EMPTY)
        assertSame(painted, shownQueue(painted, requests(ListLoad.IDLE)))
        assertEquals(ListLoad.FAILED, shownQueue(painted, requests(ListLoad.FAILED)).load)
        // Nothing painted yet: the page waits on what the core says.
        assertEquals(ListLoad.LOADING, shownQueue(null, requests(ListLoad.LOADING)).load)
    }
}
