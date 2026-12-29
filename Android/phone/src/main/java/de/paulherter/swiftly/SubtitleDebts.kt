package de.paulherter.swiftly

import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.lifecycle.repeatOnLifecycle
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import org.json.JSONArray
import org.json.JSONObject
import java.io.File

/**
 * **Downloads whose subtitles got no answer** (F-432, iOS `SubtitleDebts`). The core keeps such a title open and fetches again when it is
 * asked to catch up; this says whether asking again by itself makes sense: only while a server was silent, not when it answered without
 * the file. Written by the fetches (any thread), read by the main view.
 */
internal class SubtitleDebts {
    private var silent by mutableStateOf<Set<String>>(emptySet())
    private var running = 0

    /** A fetch is on its way; a second one would write the same files. */
    val busy: Boolean @Synchronized get() = running > 0

    @Synchronized fun began() { running++ }

    /** The fetch for [id] ended; [silent]: at least one request got no answer. */
    @Synchronized fun ended(id: String, silent: Boolean) {
        running--
        this.silent = if (silent) this.silent + id else this.silent - id
    }

    /** One of the titles still on the device waits for its server. */
    fun wait(among: Collection<String>): Boolean = among.any { it in silent }
}

/** Runs [catchUp] each time the server is back ([ServerReturn]), not for the returns before this view stood. */
@Composable
internal fun AfterServerReturn(catchUp: () -> Unit) {
    val first = remember { ServerReturn.round }
    LaunchedEffect(ServerReturn.round) {
        if (ServerReturn.round == first) return@LaunchedEffect
        // Several signs of one return count as one.
        delay(1000)
        catchUp()
    }
}

/**
 * The server may have changed while it was away: whether it offers requests is asked again. Its administrator may also switch them while
 * the app is open: heard within a minute, and sooner when the app comes back to the front.
 */
@Composable
internal fun RequestsFollowServer(app: SwiftlyApplication) {
    AfterServerReturn { app.applicationRun.launch { app.serverFactsRefresh() } }
    @Suppress("DEPRECATION")
    val lifecycle = androidx.compose.ui.platform.LocalLifecycleOwner.current.lifecycle
    LaunchedEffect(lifecycle) {
        lifecycle.repeatOnLifecycle(androidx.lifecycle.Lifecycle.State.STARTED) {
            var gap = 10_000L
            // In the app's scope: leaving the page must not cut an answer in half.
            while (true) { app.applicationRun.launch { app.requestsFollow(gap) }.join(); gap = 60_000L; delay(5_000) }
        }
    }
}

/**
 * What a download still owes comes when the server is back, not only with the next launch. On a page that asks nothing nobody would
 * notice the return, so missing subtitles are asked for themselves, at the pace of every silent page.
 */
@Composable
internal fun DownloadsCatchUp(app: SwiftlyApplication) {
    AfterServerReturn { app.downloads.sectionsCatchUp() }
    AsksWhenServerSilent(app, app.downloads.subtitlesWait) { app.downloads.sectionsCatchUp() }
}

/**
 * Once per device, before the core reads the list: up to 1.1.1.1 a silent server's answer settled a finished title as "has no subtitles",
 * and nothing asked again. Every finished title without a subtitle file is open again (`untertitelOffen`); the core settles it with the
 * server's next real answer. The video stays playable the whole time, and without a server nothing changes.
 */
internal object ReopenedSubtitles {
    const val DONE = "subtitles-reopened"

    /** Goes over `liste.json` in [downloads]; true when that is settled for good. */
    fun run(downloads: File): Boolean {
        val list = File(downloads, "liste.json")
        if (!list.exists()) return true
        // An unreadable list stays untouched: the core sets it aside itself.
        return runCatching {
            val entries = JSONArray(list.readText())
            var opened = 0
            for (i in 0 until entries.length()) {
                val o = entries.getJSONObject(i)
                if (o.optString("stand") != "fertig" || o.optBoolean(OPEN) || hasFiles(downloads, o)) continue
                o.put(OPEN, true); opened++
            }
            if (opened == 0) return@runCatching true
            val new = File(downloads, list.name + ".neu")
            new.writeText(entries.toString())
            new.renameTo(list)
        }.getOrDefault(false)
    }

    private fun hasFiles(downloads: File, o: JSONObject) =
        DownloadSubtitles.list(DownloadSubtitles.folder(downloads, DownloadItem.read(o))).isNotEmpty()

    private const val OPEN = "untertitelOffen"
}
