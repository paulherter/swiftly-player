package de.paulherter.swiftly

import de.paulherter.swiftly.rustcore.LiveChannelCard
import de.paulherter.swiftly.rustcore.LiveChannelRow
import de.paulherter.swiftly.rustcore.LiveChannelsVmInterface
import de.paulherter.swiftly.rustcore.LivePhase
import de.paulherter.swiftly.rustcore.LiveSeek
import java.lang.reflect.Proxy
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

/** F-444: a channel opened from the search, outside the chosen group, played without its name, programme, times and progress. */
class LivePlayerRowTest {
    private fun row(id: String) = LiveChannelRow(
        channel = LiveChannelCard(id = id, number = "1100", name = "Sender $id", logo = null, initials = "S", hue = 0u, favourite = false),
        now = null, next = null, progress = null, label = "", remainingText = null, afterText = null)

    /** The group lists only "favourite"; the server also has "other". Unsigned numbers give the list's methods a suffix on the JVM. */
    private val channels = Proxy.newProxyInstance(javaClass.classLoader, arrayOf(LiveChannelsVmInterface::class.java)) { _, method, args ->
        when (method.name.substringBefore('-')) {
            "rowOf" -> (args[0] as String).takeIf { it == "favourite" || it == "other" }?.let(::row)
            "rows" -> listOf(row("favourite"))
            "rowCount" -> 1
            else -> error("not asked for: ${method.name}")
        }
    } as LiveChannelsVmInterface

    @Test fun aChannelOutsideTheChosenGroupHasItsRow() {
        assertEquals("Sender other", livePlayerRow(LivePhase.Playing("other", LiveSeek.None), channels)?.channel?.name)
        assertEquals("Sender other", livePlayerRow(LivePhase.Opening("other"), channels)?.channel?.name)
    }

    @Test fun aChannelOfTheGroupKeepsItsRow() {
        assertEquals("Sender favourite", livePlayerRow(LivePhase.Playing("favourite", LiveSeek.None), channels)?.channel?.name)
    }

    @Test fun withoutAKnownChannelThereIsNoRow() {
        assertNull(livePlayerRow(LivePhase.Idle, channels))
        assertNull(livePlayerRow(LivePhase.Playing("gone", LiveSeek.None), channels))
    }
}
