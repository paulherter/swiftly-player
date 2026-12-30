package de.paulherter.swiftly.share

import android.content.Intent
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import de.paulherter.swiftly.Destination
import de.paulherter.swiftly.SwiftlyApplication

/**
 * **The build without connecting devices** (every build unless Gradle gets `-Pshare=true`). The same names as `src/share`, all
 * empty: nothing of the feature is compiled in, and the core underneath does not contain it either.
 */
@Suppress("UNUSED_PARAMETER")
object Share {
    const val BUILT = false
    val pages: Set<String> = emptySet()
    fun launched(app: SwiftlyApplication, intent: Intent?) {}
    fun start(app: SwiftlyApplication) {}
    fun storeAnswered(app: SwiftlyApplication) {}
    fun toFront(app: SwiftlyApplication) {}
    fun holds(app: SwiftlyApplication): Boolean = false
    fun ended(app: SwiftlyApplication): String? = null

    @Composable fun LinkWatcher(app: SwiftlyApplication, open: (Destination) -> Unit) {}
    @Composable fun Page(app: SwiftlyApplication, type: String, open: (Destination) -> Unit, back: () -> Unit) {}
    @Composable fun DevicesRow(app: SwiftlyApplication, open: (Destination) -> Unit) {}
    @Composable fun ReceiveCard(app: SwiftlyApplication, open: (Destination) -> Unit) {}
    @Composable fun CodeBody(app: SwiftlyApplication, close: () -> Unit, key: @Composable () -> Unit) = key()
    @Composable fun ReceiveRow(app: SwiftlyApplication, close: () -> Unit) {}
    @Composable fun TvDevicesRow(app: SwiftlyApplication, modifier: Modifier, open: (Destination) -> Unit) {}
    @Composable fun TvReceiveRow(app: SwiftlyApplication) {}
    @Composable fun TvAsk(app: SwiftlyApplication, first: FocusRequester, ask: @Composable (extra: @Composable () -> Unit) -> Unit) = ask {}
}
