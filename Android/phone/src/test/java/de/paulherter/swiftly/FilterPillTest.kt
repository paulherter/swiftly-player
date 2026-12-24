package de.paulherter.swiftly

import android.content.Context
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.snapshots.Snapshot
import androidx.test.core.app.ApplicationProvider
import de.paulherter.swiftly.rustcore.AccountRef
import de.paulherter.swiftly.rustcore.Core
import de.paulherter.swiftly.rustcore.HttpClient
import de.paulherter.swiftly.rustcore.LibraryFilter
import de.paulherter.swiftly.rustcore.LibraryIntent
import de.paulherter.swiftly.rustcore.LibrarySpec
import de.paulherter.swiftly.rustcore.LibraryVm
import de.paulherter.swiftly.rustcore.NetHeader
import de.paulherter.swiftly.rustcore.NetRequest
import de.paulherter.swiftly.rustcore.NetResponse
import de.paulherter.swiftly.rustcore.ServerKind
import de.paulherter.swiftly.rustcore.ShelfSource
import de.paulherter.swiftly.rustcore.host.AndroidKeyValueStore
import de.paulherter.swiftly.rustcore.host.AndroidPlatform
import de.paulherter.swiftly.rustcore.host.AndroidSecretStore
import de.paulherter.swiftly.rustcore.host.GcmSealer
import de.paulherter.swiftly.rustcore.host.StringPrefs
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotEquals
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import javax.crypto.spec.SecretKeySpec

/**
 * The library's filter pill reads what the core's grid stands on. It was drawn again only when the titles changed, so a filter that
 * leaves the same titles kept the old word on the pill.
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class FilterPillTest {
    private class Mem : StringPrefs {
        val m = HashMap<String, String>()
        override fun get(key: String) = m[key]
        override fun put(key: String, value: String) { m[key] = value }
        override fun remove(key: String) { m.remove(key) }
    }

    /** The same two films, whatever filter is asked for. */
    private object SameTitles : HttpClient {
        override suspend fun send(request: NetRequest): NetResponse {
            val items = listOf("f1", "f2").joinToString(",") { """{"Id":"$it","Name":"$it","Type":"Movie","ProductionYear":2015}""" }
            return NetResponse(200u.toUShort(), listOf(NetHeader("Content-Type", "application/json")),
                """{"Items":[$items],"TotalRecordCount":2}""".toByteArray(), null)
        }
    }

    private fun grid(): LibraryVm = Core(
        AndroidPlatform("Test", null) {}, AndroidSecretStore(Mem(), GcmSealer { SecretKeySpec(ByteArray(32), "AES") }),
        AndroidKeyValueStore(Mem()), SameTitles,
    ).libraryVm(AccountRef("http://phone.example.test", "u1", "TOKEN", ServerKind.JELLYFIN, "device"), "de",
        LibrarySpec(ShelfSource(null, emptyList(), "movies", false), null, "movies"))

    /** Waits for the page's own follower; the answers come on another thread. */
    private fun until(what: String, holds: () -> Boolean) {
        val end = System.currentTimeMillis() + 10_000
        while (!holds()) { Snapshot.sendApplyNotifications(); check(System.currentTimeMillis() < end) { "not reached: $what" }; Thread.sleep(20) }
    }

    @Test fun thePillFollowsAFilterThatLeavesTheSameTitles() {
        val core = grid()
        val state = LibraryState("movies", Store(ApplicationProvider.getApplicationContext<Context>()))
        // Like the page: worked out again only when a state it read has changed.
        val drawn by derivedStateOf { state.pillText }
        state.install(core, null)
        core.send(LibraryIntent.Load)
        until("two titles") { state.items.size == 2 && state.pillText != null }
        Snapshot.sendApplyNotifications()
        val before = drawn
        val titles = state.items
        assertEquals(core.pillText(), before)

        core.send(LibraryIntent.SetFilter(LibraryFilter.UNWATCHED))
        until("the filter and its titles") { state.filter == "ungesehen" && !state.loads && state.items.size == 2 }
        assertEquals(titles, state.items)
        assertNotEquals(before, core.pillText())
        until("the pill on ${core.pillText()}") { drawn == core.pillText() }
    }
}
