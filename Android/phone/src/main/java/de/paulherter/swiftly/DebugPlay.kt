package de.paulherter.swiftly

import android.content.Intent

/**
 * Debug builds only (callers check `BuildConfig.DEBUG`): launch extras the live runner (`Werkzeuge/android-live.py`) uses to
 * drive the real player without taps. `testSince` = resume seconds, `testSubtitle` = index in the subtitle track list (`-1` off),
 * `testPauseAt` = seconds to seek to and pause at once the tracks are applied, `testNext` = go to the next episode once,
 * `testReload` = `quality` (the replan the quality menu triggers) or `subtitle` (the first subtitle track, as picked in the menu) once, after
 * the pause step, then the state four seconds later (`[Test] nach ...` in the log).
 * `testSeeks` = `s1,s2,...` seconds: after the subtitle is applied the player seeks to each in turn (like the bar does, `vault`), 4 s apart,
 * and every 250 ms the log carries `[SrtProbe] pos=<ms> cue=<text on screen>` (sync runs: each test cue names its own start time).
 */
object DebugPlay {
    @Volatile var seeks: List<Double> = emptyList()
    /** Relative seeks: `r10` = 10 s on from where the player is now (a D-pad press). */
    @Volatile var seekTokens: List<String> = emptyList()
    @Volatile var seekGapMs: Long = 4000
    @Volatile var since: Double? = null
    @Volatile var subtitle: Int? = null
    @Volatile var pauseAt: Double? = null
    @Volatile var next: Boolean = false
    @Volatile var reload: String? = null
    @Volatile var source: String? = null
    /** Debug builds: device names for the hand-over sheet when no TV is in reach (`testTargets` = `A,B`). */
    @Volatile var targets: List<String> = emptyList()

    fun read(intent: Intent?) {
        since = intent?.getStringExtra("testSince")?.toDoubleOrNull()
        subtitle = intent?.getStringExtra("testSubtitle")?.toIntOrNull()
        pauseAt = intent?.getStringExtra("testPauseAt")?.toDoubleOrNull()
        seekTokens = intent?.getStringExtra("testSeeks")?.split(',')?.map { it.trim() }?.filter { it.isNotEmpty() }.orEmpty()
        seeks = seekTokens.mapNotNull { it.toDoubleOrNull() }
        seekGapMs = intent?.getStringExtra("testSeekGap")?.toLongOrNull() ?: 4000
        next = intent?.getStringExtra("testNext") == "1"
        reload = intent?.getStringExtra("testReload")
        source = intent?.getStringExtra("testSource")
        targets = intent?.getStringExtra("testTargets")?.split(',')?.filter { it.isNotBlank() }.orEmpty()
    }
}
