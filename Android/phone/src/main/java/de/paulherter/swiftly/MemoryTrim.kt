package de.paulherter.swiftly

import android.content.ComponentCallbacks2

/** What the app gives back for an `onTrimMemory` level. */
enum class MemoryTrim(val coreLevel: Int) {
    NONE(-1),
    /** The UI is hidden or the app runs a little short: the core keeps a quarter of its image memory. */
    LIGHT(0),
    /** Low or critical while running, or the process is cached: everything that can be rebuilt goes. */
    FULL(1),
}

/** The one place that maps a `ComponentCallbacks2` level to a trim. */
internal fun memoryTrimFor(level: Int): MemoryTrim = when {
    level >= ComponentCallbacks2.TRIM_MEMORY_BACKGROUND -> MemoryTrim.FULL
    level == ComponentCallbacks2.TRIM_MEMORY_RUNNING_LOW || level == ComponentCallbacks2.TRIM_MEMORY_RUNNING_CRITICAL -> MemoryTrim.FULL
    level == ComponentCallbacks2.TRIM_MEMORY_UI_HIDDEN || level == ComponentCallbacks2.TRIM_MEMORY_RUNNING_MODERATE -> MemoryTrim.LIGHT
    else -> MemoryTrim.NONE
}
