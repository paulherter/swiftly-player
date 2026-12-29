package de.paulherter.swiftly

import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.repeatOnLifecycle
import de.paulherter.swiftly.rustcore.serverRetryAfter
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import org.json.JSONObject

/**
 * **A page whose server is silent asks again by itself** (F-341, iOS `ServerBackRunner`): a server that comes back tells nobody, so
 * "Server ist abgetaucht" stood until someone pressed "Erneut versuchen". The pace is the core's (`serverRetryAfter`: 3, 6, 12, 24, then
 * every 30 s). Only while the page is on screen, the app is in front and no player is open; coming back
 * starts over. [silent]: the page shows, or stands on, the answer of a server that is away ([homeSilent]), never a refused sign-in.
 */
@Composable
internal fun AsksWhenServerSilent(app: SwiftlyApplication, silent: Boolean, ask: suspend () -> Unit) {
    TellsServerIsBack(silent)
    // Under a title that grew out of a tile the page stays composed.
    val recede = LocalPageRecede.current
    val covered by remember(recede) { derivedStateOf { recede() > 0f } }
    // An account switch loads by itself.
    AsksWhileSilent(silent && !covered && app.play.value == null, { AccountSwitchTransition.waits }, app::activeServer, ask)
}

@Composable
internal fun AsksWhileSilent(waits: Boolean, held: () -> Boolean = { false }, server: () -> String? = { null }, ask: suspend () -> Unit) {
    val question by rememberUpdatedState(ask)
    val run = rememberCoroutineScope()
    @Suppress("DEPRECATION")
    val lifecycle = androidx.compose.ui.platform.LocalLifecycleOwner.current.lifecycle
    LaunchedEffect(waits, lifecycle) {
        if (!waits) return@LaunchedEffect
        lifecycle.repeatOnLifecycle(Lifecycle.State.STARTED) {
            var tries = 0u
            while (true) {
                delay((serverRetryAfter(tries, server()) * 1000).toLong())
                if (held()) continue
                tries++
                // By the clock, not by the answer: a try that hangs is followed by the next one. In the page's own scope, because the
                // answer that ends the silence also ends this loop.
                run.launch { question() }
            }
        }
    }
}

/**
 * Whether a page of several parts stands on the silence of its server (F-433), given the [failureWord] of each part's last answer
 * (`null`: it answered). One part is enough, a part with old content too. A refusal or an unreadable answer in any part means the server
 * did speak: then nothing is asked again, also when another part's silence is older than that.
 */
internal fun partsSilent(vararg causes: String?): Boolean = causes.filterNotNull().let { it.isNotEmpty() && it.all(::homeSilent) }

/**
 * Similar titles and extras of a title page, from the core's `titleField`. `null`: not fetched, so the page keeps what it shows.
 * [cause] is why the similar titles are missing, `null` when they are there (an empty row is an answer too).
 */
internal class TitleField(val similar: List<GridTile>?, val extras: List<Extra>?, val cause: String?) {
    companion object {
        /** An answer other than silence: the page offers the retry, but never asks by itself. The core gives no reason, so the words stay neutral. */
        const val REFUSED = "antwort"

        fun read(o: JSONObject): TitleField {
            val missing = o.optBoolean("aehnlicheFehlt", false)
            val extras = o.fieldList("extras") { Extra(it.getString("id"), it.getString("name"), it.fieldText("bild"), it.fieldText("laufzeit"), it.optString("row_key").ifEmpty { it.getString("id") }) }
            return TitleField(
                similar = if (missing) null else o.fieldList("aehnliche") { gridTileRead(it) },
                // The core has no word for missing extras: next to missing similar titles an empty list says nothing.
                extras = extras.takeUnless { missing && it.isEmpty() },
                cause = when {
                    !missing -> null
                    o.optBoolean("schweigt", false) -> "offline"
                    else -> REFUSED
                },
            )
        }

        /** The whole call failed. */
        fun failed(e: Exception) = TitleField(null, null, failureWord(e) ?: REFUSED)
    }
}

/** Whether the page still waits for its next titles. Stays while a try is on its way: the pace goes on instead of starting over with every try. */
internal fun nextPageSilent(before: Boolean, loading: Boolean, failed: Boolean): Boolean = if (loading) before else failed
