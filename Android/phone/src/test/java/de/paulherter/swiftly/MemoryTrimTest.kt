package de.paulherter.swiftly

import org.junit.Assert.assertEquals
import org.junit.Test

/** u9b-3: what the app releases for each `onTrimMemory` level, and the level the core is told. */
class MemoryTrimTest {
    @Test fun nothingBelowTheModerateLevel() {
        assertEquals(MemoryTrim.NONE, memoryTrimFor(0))
    }

    @Test fun hiddenUiAndModerateRunningTrimLightly() {
        assertEquals(MemoryTrim.LIGHT, memoryTrimFor(20))   // TRIM_MEMORY_UI_HIDDEN
        assertEquals(MemoryTrim.LIGHT, memoryTrimFor(5))    // TRIM_MEMORY_RUNNING_MODERATE
    }

    @Test fun lowCriticalAndBackgroundLevelsDropEverythingRebuildable() {
        for (level in intArrayOf(10, 15, 40, 60, 80)) assertEquals("level $level", MemoryTrim.FULL, memoryTrimFor(level))
    }

    @Test fun coreLevelFollowsTheTrim() {
        assertEquals(0, MemoryTrim.LIGHT.coreLevel)
        assertEquals(1, MemoryTrim.FULL.coreLevel)
    }
}
