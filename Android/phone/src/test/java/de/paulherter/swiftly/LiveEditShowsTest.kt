package de.paulherter.swiftly

import de.paulherter.swiftly.rustcore.LivePageNotice
import de.paulherter.swiftly.rustcore.LivePageNoticeAction
import de.paulherter.swiftly.rustcore.LivePageNoticeKind
import de.paulherter.swiftly.rustcore.LivePageState
import de.paulherter.swiftly.rustcore.LivePageTrouble
import de.paulherter.swiftly.rustcore.LivePageTroubleKind
import org.junit.Assert.assertEquals
import org.junit.Test

/** "Sender bearbeiten" opened from the settings before Live TV was ever open stayed empty without a word (F-222). */
class LiveEditShowsTest {
    private val none = LivePageNotice(LivePageNoticeKind.NO_CHANNELS, "Keine Sender", "", LivePageNoticeAction.REFRESH, "Aktualisieren", true)

    @Test fun anEmptyListAlwaysSaysWhy() {
        assertEquals(LiveEditShows.Loading, liveEditShows(null, false))
        assertEquals(LiveEditShows.Loading, liveEditShows(LivePageState.Loading, false))
        assertEquals(LiveEditShows.Empty(none), liveEditShows(LivePageState.Empty(none), false))
        assertEquals(LiveEditShows.Failed("offline"), liveEditShows(LivePageState.Offline(LivePageTrouble(LivePageTroubleKind.UNREACHABLE, "")), false))
        assertEquals(LiveEditShows.Failed("server"), liveEditShows(LivePageState.Error(LivePageTrouble(LivePageTroubleKind.SERVER, "")), false))
    }

    @Test fun knownChannelsStay() {
        assertEquals(LiveEditShows.Channels, liveEditShows(LivePageState.Error(LivePageTrouble(LivePageTroubleKind.SERVER, "")), true))
        assertEquals(LiveEditShows.Channels, liveEditShows(null, true))
    }
}
