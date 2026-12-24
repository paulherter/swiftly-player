// Twin of Parts/PartsDevice.swift: which kind of device a part draws for. The parts of one family share one design; the device
// only changes sizes, the pointer's hover, the remote's focus and the touch reach. Android: `mac` becomes `desktop` (a
// Chromebook or desktop-windowing session with a pointer); `current` is read from the configuration.
package de.paulherter.swiftly.design.parts

import android.content.Context
import android.content.pm.PackageManager
import android.content.res.Configuration
import androidx.compose.runtime.Composable
import androidx.compose.runtime.ReadOnlyComposable
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalContext

enum class SwiftlyDevice {
    Phone, Pad, Tv, Desktop;

    /** A finger (phone, pad) reaches 44 pt; a pointer or a remote does not need the reach. */
    val isTouch: Boolean get() = this == Phone || this == Pad

    companion object {
        /** The width from which a touch screen counts as a pad (Android's own "sw600dp" tablet line). */
        private const val padSmallestWidthDp = 600

        fun from(configuration: Configuration, context: Context): SwiftlyDevice = when {
            configuration.uiMode and Configuration.UI_MODE_TYPE_MASK == Configuration.UI_MODE_TYPE_TELEVISION -> Tv
            context.packageManager.hasSystemFeature(PackageManager.FEATURE_PC) -> Desktop
            configuration.smallestScreenWidthDp >= padSmallestWidthDp -> Pad
            else -> Phone
        }

        /** The device the code runs on; a page or preview can override it with [LocalSwiftlyDevice]. */
        val current: SwiftlyDevice
            @Composable @ReadOnlyComposable get() = LocalSwiftlyDevice.current ?: from(LocalConfiguration.current, LocalContext.current)
    }
}

/** Set to draw for another device than the running one (previews, tests); `null` = read the configuration. */
val LocalSwiftlyDevice = compositionLocalOf<SwiftlyDevice?> { null }
