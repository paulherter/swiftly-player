package de.paulherter.swiftly

import de.paulherter.swiftly.rustcore.CoreException
import de.paulherter.swiftly.rustcore.LoadFailKind
import de.paulherter.swiftly.rustcore.LoadState
import de.paulherter.swiftly.rustcore.ServerStartWords
import de.paulherter.swiftly.rustcore.refusalSentence
import de.paulherter.swiftly.rustcore.serverStartWords
import de.paulherter.swiftly.shared.translated
import androidx.compose.runtime.snapshotFlow
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.withContext
import org.json.JSONObject

/**
 * **A page follows the reloads the core starts by itself** (a change from another device through the server socket,
 * a link that came back after a real drop, a delete, a switch that changes what lists show, F-426): the core counts them per account (`Core.listsStaleAfter`), and a
 * page that reads its rows one-shot reloads when the count moves, as the core's own Home and library models do
 * (`CacheChange::ListsStale`; Apple: `followSettledChanges`). Call it from a `LaunchedEffect`: it runs until cancelled.
 *
 * A burst of messages (marking a season watched) reloads once: the count is read again after a short pause. A signal that
 * arrives while the page loads waits for that load and then reloads once more, so no change is lost. `reload` keeps the
 * rows on screen (no spinner, no blanking).
 */
internal suspend fun followListsStale(app: SwiftlyApplication, busy: () -> Boolean, reload: suspend () -> Unit) {
    var seen = withContext(Dispatchers.IO) { app.rk.listsStaleVersion() }
    while (true) {
        withContext(Dispatchers.IO) { app.rk.listsStaleAfter(seen) }
        delay(1000)
        seen = withContext(Dispatchers.IO) { app.rk.listsStaleVersion() }
        snapshotFlow(busy).first { !it }
        reload()
    }
}

/**
 * Why the Home answer is a failure, from the core's own state (`zustand` / `ausfall` in the answer of `Kern.home`, the
 * shared `Load` of the page): `offline`, `server`, `abgelehnt`, `verwehrt` or `unlesbar`; `null` for content and for a server that
 * answered with nothing. A page that only draws `reihen` shows an empty screen for all of them.
 */
internal fun homeFailure(json: String): String? =
    runCatching { JSONObject(json).takeIf { it.optString("zustand") in setOf("offline", "fehler") }?.optString("ausfall") }.getOrNull()?.takeIf { it.isNotEmpty() }

/**
 * The two failures whose words are "does not answer" (`offline`, `server`): over rows that are already on the page the notice
 * stands above them (`HomeView` on iPhone, `home.rs` on the desktop). A refused sign-in or an unreadable answer have their own page.
 */
internal fun homeSilent(failure: String?): Boolean = failure == "offline" || failure == "server"

/**
 * **Why a page failed, as one state** (r12-r8): the icon and the buttons of the error page come from this, never from comparing words.
 * `Refused` (the server or plex.tv turned the token down) offers "Neu anmelden" (the u7-5 route) and a lock; the rest only retry.
 * `Forbidden` (403: the sign-in is fine, the server says no for now, e.g. outside a child's hours) keeps the lock and only retries.
 */
enum class PageFailure(val glyph: de.paulherter.swiftly.shared.Glyph, val offersSignIn: Boolean) {
    Offline(de.paulherter.swiftly.shared.Glyph.WlanDisruption, false),
    Server(de.paulherter.swiftly.shared.Glyph.WlanDisruption, false),
    Refused(de.paulherter.swiftly.shared.Glyph.Padlock, true),
    Forbidden(de.paulherter.swiftly.shared.Glyph.Padlock, false),
    Unreadable(de.paulherter.swiftly.shared.Glyph.WlanDisruption, false);

    /** The main button of the page: "Neu anmelden" when the token was refused, otherwise a retry. */
    val primary: PageAction get() = if (offersSignIn) PageAction.SignInAgain else PageAction.Retry
    /** The quiet button next to it: the retry stays reachable after a refusal. */
    val quiet: PageAction? get() = if (offersSignIn) PageAction.Retry else null

    companion object {
        /** The core's word (`offline`, `server`, `abgelehnt`, `verwehrt`, `unlesbar`; [pageFailureWord]); no word reads like a server that does not answer. */
        fun of(word: String?): PageFailure = when (word) {
            "abgelehnt" -> Refused
            "verwehrt" -> Forbidden
            "unlesbar" -> Unreadable
            "server" -> Server
            else -> Offline
        }
    }
}

/** What a button of the error page does. */
enum class PageAction { Retry, SignInAgain }

/**
 * Heading and sentence of the whole-page Home error for a [homeFailure]; the words of `LoadFailure::copy` in the core. A 403 says why in
 * our own words, in the language of the app (`refusal`, never the server's text), without a known reason a short neutral line.
 * `server`: the whole address behind the name `address`, `null` when the page does not know it. `starting`: the core's words for a server
 * that says it is starting, `null` for every other one.
 */
internal fun homeTrouble(address: String, failure: String?, server: String? = null, starting: (String) -> ServerStartWords? = ::serverStartWords,
                         refusal: () -> String? = ::refusalSentence): Pair<String, String> = when (failure) {
    "verwehrt" -> translated("Nicht verfügbar") to (refusal() ?: translated("Das hat nicht geklappt."))
    "abgelehnt" -> translated("Anmeldung abgelehnt") to translated("%@ hat die Anmeldung abgelehnt. Wechsel den Server oder melde dich neu an.", address)
    "unlesbar" -> translated("Antwort unlesbar") to translated("%@ hat etwas geschickt, das die App nicht lesen kann. Versuch es gleich nochmal.", address)
    else -> server?.let(starting)?.let { it.title to it.text } ?: (translated("Server ist abgetaucht") to translated("%@ antwortet nicht. Läuft er noch, oder hängt das WLAN?", address))
}

/**
 * The word the core put in front of a failed page call (`swiftly_vm::legacy_failure_message`: `"abgelehnt: ..."`), the same words
 * as `homeFailure`; `null` for any other text.
 */
internal fun pageFailureWord(message: String?): String? =
    listOf("offline", "server", "abgelehnt", "verwehrt", "unlesbar").firstOrNull { message?.startsWith("$it: ") == true }

/** Why a call of the core failed, in the core's word; `null` when the message names none. */
internal fun failureWord(e: Throwable): String? = pageFailureWord((e as? CoreException.Failed)?.detail ?: e.message)

/** Why a view model of the core stands on a failure, in the same words; `null` while it has none. Every page reads it here. */
internal fun failureWord(load: LoadState): String? = when (load) {
    is LoadState.Offline -> "offline"
    is LoadState.Failed -> when (load.kind) {
        LoadFailKind.SERVER -> "server"
        LoadFailKind.DENIED -> "abgelehnt"
        LoadFailKind.FORBIDDEN -> "verwehrt"
        LoadFailKind.UNREADABLE -> "unlesbar"
    }
    else -> null
}
