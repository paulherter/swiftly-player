package de.paulherter.swiftly.support

import androidx.compose.runtime.Composable
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import de.paulherter.swiftly.Region
import de.paulherter.swiftly.SwiftlyApplication
import de.paulherter.swiftly.design.parts.WinterSnowBehind
import de.paulherter.swiftly.design.parts.WinterSnowFront

/** Whether Winter may snow here (iOS `seasonSnowAllowed`): the area says it for its root page ([snows]). */
val LocalSeasonSnow = compositionLocalOf { true }

/** The areas whose root page snows: Start, Filme, Serien, Suche, Live TV and Anfragen (iOS `Region.snows`). */
val Region.snows: Boolean get() = when (this) {
    Region.Start, Region.Movies, Region.Series, Region.Search, Region.LiveTv, Region.Requests -> true
    else -> false
}

/**
 * Whether the worn look snows now: Winter, inside its window, the effects switch on (the same rule as `SnowFallFrame`
 * on Apple: the core's `looksEffects` has no block for Home).
 */
@Composable
private fun rememberSnowShown(app: SwiftlyApplication, playing: Boolean): Boolean {
    if (!LocalSeasonSnow.current) return false
    val looks = app.looks
    val info = looks.info(looks.palette.value.look)
    if (info.season?.id != "winter") return false
    // Reads effectsOn here so a switch change recomposes.
    val on = looks.effectsOn.value
    return on && looks.effects(playing, false, true).optString("batBlock") == ""
}

/** "Remove animations" (animator scale 0): the snow shows as one still picture instead of none. */
@Composable
private fun rememberSnowStill(): Boolean {
    val context = LocalContext.current
    return android.provider.Settings.Global.getFloat(context.contentResolver, android.provider.Settings.Global.ANIMATOR_DURATION_SCALE, 1f) == 0f
}

/** The snow behind a page's content: put it under the page, over the ground. */
@Composable
fun SnowBehind(app: SwiftlyApplication, modifier: Modifier = Modifier) {
    if (!rememberSnowShown(app, false)) return
    WinterSnowBehind(running = true, modifier = modifier.fillMaxSize(), still = rememberSnowStill())
}

/** The crystals in front of a page's content. */
@Composable
fun SnowFront(app: SwiftlyApplication, modifier: Modifier = Modifier) {
    if (!rememberSnowShown(app, false)) return
    WinterSnowFront(running = true, modifier = modifier.fillMaxSize(), still = rememberSnowStill())
}
