package de.paulherter.swiftly

import de.paulherter.swiftly.rustcore.legacyStopsProcess
import android.content.Context
import de.paulherter.swiftly.shared.Texts
import de.paulherter.swiftly.rustcore.AccountRef
import de.paulherter.swiftly.rustcore.Core
import de.paulherter.swiftly.rustcore.LegacyLibraryPageRequest
import de.paulherter.swiftly.rustcore.LegacyFileTracks
import de.paulherter.swiftly.rustcore.LegacyTechCounters
import de.paulherter.swiftly.rustcore.LegacyTickReading
import de.paulherter.swiftly.rustcore.LegacyTracksSelect
import de.paulherter.swiftly.rustcore.CoreException
import de.paulherter.swiftly.rustcore.FilterPick
import de.paulherter.swiftly.rustcore.FilterSheetPart
import de.paulherter.swiftly.rustcore.LibraryFilter
import de.paulherter.swiftly.rustcore.LegacyDetail
import de.paulherter.swiftly.rustcore.LegacyPlexDetail
import de.paulherter.swiftly.rustcore.LegacyHoldCounters
import de.paulherter.swiftly.rustcore.LegacyLibrary
import de.paulherter.swiftly.rustcore.LegacyPlayback
import de.paulherter.swiftly.rustcore.PlayerMenu
import de.paulherter.swiftly.rustcore.LegacyLogin
import de.paulherter.swiftly.rustcore.legacySubtitleFileStyleAdjustable
import de.paulherter.swiftly.rustcore.legacyItemImage
import de.paulherter.swiftly.rustcore.legacyUserImage
import de.paulherter.swiftly.rustcore.LegacyPlexSignIn
import de.paulherter.swiftly.rustcore.NetHeader
import de.paulherter.swiftly.rustcore.ProfileSyncRan
import de.paulherter.swiftly.rustcore.ProfileSyncRound
import de.paulherter.swiftly.rustcore.ProfileSyncSeerr
import de.paulherter.swiftly.rustcore.SettingsSyncOutcome
import de.paulherter.swiftly.rustcore.ServerKind
import de.paulherter.swiftly.rustcore.SettingsStore
import de.paulherter.swiftly.rustcore.SignedInServer
import de.paulherter.swiftly.rustcore.host.AndroidDatagramHost
import de.paulherter.swiftly.rustcore.host.AndroidHttpClient
import de.paulherter.swiftly.rustcore.host.AndroidKeyValueStore
import de.paulherter.swiftly.rustcore.host.AndroidLanguageNames
import de.paulherter.swiftly.rustcore.host.AndroidPlatform
import de.paulherter.swiftly.rustcore.host.AndroidSecretStore
import de.paulherter.swiftly.rustcore.host.DownloadIndexStore
import de.paulherter.swiftly.rustcore.host.GcmSealer
import de.paulherter.swiftly.rustcore.host.SharedStringPrefs
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.withContext
import kotlinx.coroutines.future.await
import kotlinx.coroutines.future.future
import kotlinx.coroutines.launch
import org.json.JSONObject
import java.io.File
import java.util.concurrent.CompletableFuture

/**
 * **The Rust core behind the old `Kern` calls.** Same names, same argument types, same JSON answers, so the Compose
 * code only changed the receiver (the old receiver was replaced by `app.rk`). Every moved call is compared with the
 * Swift answer by the golden tests (`Android/golden`, `LegacyXParityTest`).
 *
 * - The account comes from the session JSON the app already hands `Kern.sessionSet` ([sessionSet]); one set of per-account
 *   objects (library state, detail state) is built from it, on first use and off the main thread.
 * - **Plex is on the core for the title pages and the playback; the rest stays on the Swift path until it is compared; so does everything while there is no
 *   session or the Rust library fails to start. Without a core there is no fallback: the call fails loudly (`noCore`).
 * - A failure reads like the Swift one: the readable sentence is the exception's message.
 */
class RustKern(private val app: SwiftlyApplication) {
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.IO)

    private class Rust(
        val core: Core, val account: AccountRef, val library: LegacyLibrary, val detail: LegacyDetail,
        val playback: LegacyPlayback,
    ) {
        /** "Continue here" / "play on" server calls of this account. */
        val takeover: de.paulherter.swiftly.rustcore.TakeoverCalls by lazy { core.takeoverCalls(account) }
        /** Watching together and the control channel; built on first use, Jellyfin only. */
        @Volatile var syncPlay: RustSyncPlay? = null
    }

    @Volatile private var session: AccountRef? = null
    @Volatile private var userName = ""
    @Volatile private var sessionJson: String? = null
    @Volatile private var plex = false
    /** The Plex server's own name ("Wohnzimmer") as the sign-in stored it: a Plex server does not say it when it is asked for its version. */
    @Volatile private var plexServerName = ""
    @Volatile private var rust: Rust? = null
    @Volatile private var core: Core? = null
    private val barrier = Any()
    private var always = true
    private var megabit = 0L
    /**
     * The libraries switched off (`bibliothekenAus`, synced from the other devices), read at every call. The core's library
     * rule drops them from home, search and the library lists; the shell never filters itself.
     */
    @Volatile var librariesOff: () -> List<String> = { emptyList() }
    private var serverExtractsText = false
    private var downloadsList = "[]"
    private var withoutNetwork = false
    /** The title that is open runs in the Rust core (otherwise in the Swift one: a group, a stored file, Plex). */
    @Volatile private var onRust = false
    private class Plays(val playback: LegacyPlayback)
    /** The open title's playback object (Jellyfin/Emby: the per-account one; Plex: its own). */
    @Volatile private var current: Plays? = null
    @Volatile private var plexPlay: Pair<AccountRef, LegacyPlayback>? = null

    /** The account of a stored session, as the core's calls name it. */
    private fun accountOf(o: JSONObject) = AccountRef(
        o.optString("serverURL"), o.optString("userID"), o.optString("accessToken"),
        when (o.optString("kind", "jellyfin")) { "emby" -> ServerKind.EMBY; "plex" -> ServerKind.PLEX; else -> ServerKind.JELLYFIN },
        app.store.devicesIdentifier(),
        // Plex only: what the core needs to ask plex.tv for the server's addresses again.
        o.optJSONObject("plex")?.optString("machineIdentifier")?.takeIf { it.isNotEmpty() },
        o.optJSONObject("plex")?.optString("accountToken")?.takeIf { it.isNotEmpty() },
        o.optJSONObject("plex")?.optBoolean("isLocal"),
    )

    /** The session of a sign-in with the address it is recorded under; [refused]: the address of the row "sign in again" it came from. */
    fun sessionSettled(json: String, refused: String?, bundle: String): String =
        runCatching { login().sessionSettled(json, refused, bundle) }.onFailure { AppLog.writeOut("[Anmeldung] sessionSettled failed: $it") }.getOrDefault(json)

    /** Called whenever `Kern.sessionSet` is: the account the moved calls answer for. */
    fun sessionSet(json: String) {
        runCatching { login().sessionSet(json) }
        val o = runCatching { JSONObject(json) }.getOrNull()
        synchronized(barrier) {
            sessionJson = json.takeIf { o != null }
            // A new account: the old one's control channel and group end with it.
            rust?.syncPlay?.controlEnd()
            idleEnd()
            rust = null
            if (o == null) { session = null; plexDetail = null; plexLib = null; plexPlay = null; current = null; plex = false; return }
            userName = o.optString("userName")
            val kind = o.optString("kind", "jellyfin")
            plex = kind == "plex"
            plexServerName = o.optJSONObject("plex")?.optString("serverName").orEmpty()
            session = accountOf(o)
            // A stored Plex address on http outside the home network: the server may have https by now, so it is chosen anew at
            // the start (as `PlexClient.leavePublicHTTP` on Apple). Nothing found, or no plex.tv: it stays.
            val stored = session
            if (plex && stored != null && stored.baseUrl.startsWith("http://", ignoreCase = true) && o.optJSONObject("plex")?.optBoolean("isLocal") != true)
                scope.launch { plexHeal(stored) }
        }
    }

    /** There is no second core any more: a call that needs the account's objects fails loudly when they did not start. */
    private fun noCore(call: String): Nothing = throw IllegalStateException("[Kern] $call: no core for this account (no session or the Rust core did not start)")

    /** The current account's kind (`jellyfin`, `emby`, `plex`); `jellyfin` without a session. */
    fun kind(): String = when (session?.serverKind) { ServerKind.EMBY -> "emby"; ServerKind.PLEX -> "plex"; else -> "jellyfin" }

    /** Live TV of the current account (the core's `LiveTv`); `LiveStore` mirrors it for the tab and the player. */
    fun liveTv(): de.paulherter.swiftly.rustcore.LiveTv =
        core().liveTv(session ?: noCore("liveTv"), de.paulherter.swiftly.shared.Texts.language, 1_000_000_000L)

    /** `Kern.can`: whether the current server can do this (`ServerCapability` raw value). */
    fun can(capability: String): Boolean = core().legacyCan(session?.serverKind ?: ServerKind.JELLYFIN, capability)

    /** Whether the "Anfragen" area exists for this account ([requestsOffered]); an Engine stored as Jellyfin counts as the Engine it is. */
    fun requestsOffered(): Boolean = requestsOffered(core(), if (app.seerrAtEngine()) asEngine() ?: session else session) { app.seerrStored() != null }

    /** The current account as its Engine's: stored accounts count as Jellyfin, and the core asks only an Engine for its facts. */
    private fun asEngine(): AccountRef? = session?.takeIf { it.serverKind == ServerKind.JELLYFIN }?.copy(serverKind = ServerKind.SWIFTLY)

    /** What the core last learned about the current account's Engine; asks nobody. */
    fun engineFacts(): de.paulherter.swiftly.rustcore.ServerFacts? = asEngine()?.let { core().serverFacts(it) }

    /** Asks the current account's Engine for its facts; without an answer the last ones, `null` without an account. */
    suspend fun engineFactsAsk(): de.paulherter.swiftly.rustcore.ServerFacts? {
        val account = asEngine() ?: return null
        return try { core().probeServer(account) } catch (e: kotlinx.coroutines.CancellationException) { throw e } catch (_: Exception) { runCatching { core().serverFacts(account) }.getOrNull() }
    }

    /** Whether a Swiftly Engine answers at [address]; asked without any sign-in. `null`: no answer. */
    suspend fun engineAt(address: String): Boolean? = serverCheck(address)?.let { it.kind == ServerKind.SWIFTLY }

    /** What the server at [address] says about itself: an Engine with its own name and version, any other as Jellyfin. `null`: no answer. */
    suspend fun serverCheck(address: String): de.paulherter.swiftly.rustcore.ServerCheck? = try {
        core().accountsModel(app.store.devicesIdentifier().lowercase(), language).checkServer(address, ServerKind.JELLYFIN)
    } catch (e: kotlinx.coroutines.CancellationException) { throw e } catch (_: Exception) { null }

    /** `Kern.serverName`. */
    fun serverName(): CompletableFuture<String> = scope.future { try { core().legacyServerName(session ?: noCore("serverName")).ifEmpty { if (plex) plexServerName else "" } } catch (e: Throwable) { throw unwrap<Unit>(e) } }

    /** `Kern.accountDefaults`: `nextAutomatic|downloadRight|convertAllowed|qualitySelectable`, `|||1` without an answer. */
    fun accountDefaults(): CompletableFuture<String> = scope.future {
        val a = session ?: return@future "|||1"
        try { core().legacyAccountDefaults(a) } catch (e: Throwable) { if (e is kotlinx.coroutines.CancellationException) throw e; "|||1" }
    }

    /** A Plex server moved to another address (the session to store) or no longer accepts the token (`Kern.sessionEvents`). */
    @Volatile private var plexMoved = ""
    @Volatile private var plexRejected = false

    /** What happened to the connected Plex server since the last call: `{"moved": <session JSON or "">, "revoked": <bool>}`. */
    fun sessionEvents(): CompletableFuture<String> = scope.future {
        val moved = plexMoved.also { plexMoved = "" }
        val rejected = plexRejected.also { plexRejected = false }
        // A single title can answer 401 too, so the token is asked once before it counts (`sessionAppliesStill`).
        // Without a network the answer is "applies" (nobody is signed out).
        val revoked = rejected && !(try { loginCall { it.sessionApplies() }.await() } catch (e: Throwable) { if (e is kotlinx.coroutines.CancellationException) throw e; true })
        JSONObject().put("moved", moved).put("revoked", revoked).toString()
    }

    /** Called when the account signs out. */
    fun sessionClear() = synchronized(barrier) { runCatching { login().sessionClear() }; rust?.syncPlay?.controlEnd(); session = null; rust = null; plexDetail = null; plexLib = null; plexPlay = null; current = null; plex = false }

    /** Called with the playback settings (`Kern.playbackSelection`). */
    fun playbackSelection(alwaysDirectPlay: Boolean, megabit: Long) {
        synchronized(barrier) { always = alwaysDirectPlay; this.megabit = megabit; rust?.detail?.playbackSelection(alwaysDirectPlay, megabit); plexDetail?.second?.playbackSelection(alwaysDirectPlay, megabit); anyPlayback()?.playbackSelection(alwaysDirectPlay, megabit) }
    }

    private val language get() = Texts.language

    /** The core, built on first use (call off the main thread). */
    fun core(): Core = core ?: synchronized(barrier) {
        core ?: Core(
            AndroidPlatform.of(app) { AppLog.writeOut("[Kern] $it") },
            // The app's own secret store, not a second one: one sealer, one Keystore key, one cache for `konten.tresor` (`Store.secrets`).
            app.store.secrets,
            // The downloads list is the old `Downloads/liste.json` (same file, same JSON); every other key is the core's own.
            // Sort, filter and the Merkliste kind stay in the app's own file under their old names (`AppKeysStore`); nothing is copied.
            AppKeysStore(app.store, app.store::forget,
                DownloadIndexStore(File(app.filesDir, "Downloads"), AndroidKeyValueStore(SharedStringPrefs(app.getSharedPreferences("swiftly-core", Context.MODE_PRIVATE))))),
            AndroidHttpClient(prepare = { url, headers ->
                ownHeadersFields(url).forEach { (n, v) -> headers.removeAll { it.name.equals(n, true) }; headers.add(NetHeader(n, v)) }
            }),
        ).also {
            it.setLanguageNames(AndroidLanguageNames())
            // On a TV the genres are always their own rows (the core ignores the chip setting there and hides its row).
            if (app.isTv) it.setDeviceIsTv(true)
            // The TV's tiles are larger than a phone's: the sizes the Apple TV asks for (`AppCore`).
            if (app.isTv) it.setTileImageSizes(600u, 900u)
            // Once at start: the guide ruler, day cuts and programme times count in the device's zone (asked at every use, so DST follows).
            it.setTimeZone(object : de.paulherter.swiftly.rustcore.TimeZoneSource {
                override fun offsetMinutes(utcMs: Long): Int =
                    java.time.ZoneId.systemDefault().rules.getOffset(java.time.Instant.ofEpochMilli(utcMs)).totalSeconds / 60
            })
            core = it
        }
    }

    /** The per-account objects, or `null` when the Swift path answers (Plex, no session, a start failure). */
    private fun rustOrNull(): Rust? {
        rust?.let { return it }
        val account = session ?: return null
        if (plex) return null
        return synchronized(barrier) {
            rust ?: runCatching {
                val c = core()
                val detail = c.legacyDetail(account, language).also { it.playbackSelection(always, megabit) }
                Rust(c, account, c.legacyLibrary(account, language), detail,
                    c.legacyPlayback(account, language).also { it.playbackSelection(always, megabit); it.setServerExtractsText(serverExtractsText); it.setNoDolbyVisionDecoder(!PlayerEngine.dolbyVisionAnyDecoder()); PlayerEngine.videoDecoders?.let { d -> it.setVideoDecoders(d) }; PlayerEngine.audioDecoders?.let { d -> it.setAudioDecoders(d) }; it.setDownloads(downloadsList, withoutNetwork) })
            }.onFailure { AppLog.writeOut("[Kern] Rust-Kern startet nicht: ${it.message}") }.getOrNull()?.also { rust = it; AppLog.writeOut("[Kern] Rust-Kern aktiv (${account.serverKind})") }
        }
    }

    /** The Plex title pages of the current session's account (title, series, episodes, trailers, person, watched, refresh). */
    @Volatile private var plexDetail: Pair<AccountRef, LegacyPlexDetail>? = null
    fun plexDetail(): LegacyPlexDetail? = plexDetailOrNull()
    private fun plexDetailOrNull(): LegacyPlexDetail? {
        val account = session ?: return null
        if (!plex) return null
        plexDetail?.let { if (it.first == account) return it.second }
        return synchronized(barrier) {
            plexDetail?.takeIf { it.first == account }?.second ?: runCatching {
                core().legacyPlexDetail(account, language).also { it.playbackSelection(always, megabit) }
            }.onFailure { AppLog.writeOut("[Kern] Plex-Detail startet nicht: ${it.message}") }.getOrNull()?.also { plexDetail = account to it }
        }
    }

    /** A detail call: Jellyfin/Emby and Plex answer from the core, the Swift path only when the core object did not start. */
    private inline fun dfut(
        crossinline jf: suspend (LegacyDetail) -> String, crossinline px: suspend (LegacyPlexDetail) -> String, swift: () -> CompletableFuture<String>,
    ): CompletableFuture<String> {
        if (!plex) return fut({ jf(it.detail) }, swift)
        val d = plexDetailOrNull() ?: return swift()
        return scope.future { try { px(d) } catch (e: Throwable) { if (e !is kotlinx.coroutines.CancellationException) AppLog.writeOut("[Kern] Plex-Aufruf fehlgeschlagen: ${e.message}"); throw unwrap<Unit>(e) } }
    }

    /** The library section state of a Plex account (the same object type as the per-account one). */
    @Volatile private var plexLib: Pair<AccountRef, LegacyLibrary>? = null
    private fun libOrNull(): LegacyLibrary? = libraryRaw()?.also { it.setLibrariesOff(librariesOff()) }
    private fun libraryRaw(): LegacyLibrary? {
        rustOrNull()?.let { return it.library }
        val account = session ?: return null
        if (!plex) return null
        plexLib?.let { if (it.first == account) return it.second }
        return synchronized(barrier) {
            plexLib?.takeIf { it.first == account }?.second ?: runCatching { core().legacyLibrary(account, language) }
                .onFailure { AppLog.writeOut("[Kern] Plex-Bibliothek startet nicht: ${it.message}") }.getOrNull()?.also { plexLib = account to it }
        }
    }
    private inline fun libFut(crossinline body: suspend (LegacyLibrary) -> String, swift: () -> CompletableFuture<String>): CompletableFuture<String> {
        val l = libOrNull() ?: return swift()
        return scope.future { try { body(l) } catch (e: Throwable) { if (e !is kotlinx.coroutines.CancellationException) AppLog.writeOut("[Kern] Rust-Aufruf fehlgeschlagen: ${e.message}"); throw unwrap<Unit>(e) } }
    }

    /**
     * The core's grid for one remembered place: **the only owner of its sort, direction and filter** (`LibraryVm`). [name] is the
     * remember name (`movies`, `tvshows`, `merkliste`); the grid itself is only asked for what it remembers and for the picks.
     * `null` without a session or when the core did not start. Call off the main thread. Without a [name] nothing is remembered (a collection).
     */
    fun libraryVm(art: String?, name: String?, source: de.paulherter.swiftly.rustcore.ShelfSource? = null): de.paulherter.swiftly.rustcore.LibraryVm? {
        val account = session ?: return null
        return runCatching {
            core().libraryVm(account, language, de.paulherter.swiftly.rustcore.LibrarySpec(
                source ?: de.paulherter.swiftly.rustcore.ShelfSource(null, emptyList(), art, false), null, name))
        }.onFailure { AppLog.writeOut("[Kern] Bibliothek-Speicher startet nicht: ${it.message}") }.getOrNull()
    }

    /** The account the moved calls answer for (Plex included), `null` without a session. */
    fun account(): AccountRef? = session

    /** The title/series/download object of the current account, `null` when the Swift path answers (Plex, no session). */
    fun detail(): LegacyDetail? = rustOrNull()?.detail

    private fun <T> unwrap(e: Throwable): Throwable = when (e) {
        is CoreException.Failed -> RuntimeException(e.detail)
        else -> e
    }

    private inline fun fut(crossinline body: suspend (Rust) -> String, swift: () -> CompletableFuture<String>): CompletableFuture<String> {
        val r = rustOrNull() ?: return swift()
        return scope.future { try { body(r) } catch (e: Throwable) { if (e !is kotlinx.coroutines.CancellationException) AppLog.writeOut("[Kern] Rust-Aufruf fehlgeschlagen: ${e.message}"); throw unwrap<Unit>(e) } }
    }

    /**
     * For the calls the core answers from the account alone (Home, Library page, genres, watchlist, search): Plex included, they
     * are compared old against new (`LegacyPlexParityTest`). A start failure of the per-account objects does not matter here.
     */
    private inline fun acct(crossinline body: suspend (Core, AccountRef) -> String, swift: () -> CompletableFuture<String>): CompletableFuture<String> {
        val account = session ?: return swift()
        if (!plex) return fut({ body(it.core, it.account) }, swift)
        return scope.future {
            try { body(core(), account) } catch (e: Throwable) {
                if (e is kotlinx.coroutines.CancellationException) throw e
                AppLog.writeOut("[Kern] Rust-Aufruf fehlgeschlagen: ${e.message}")
                // A moved server: ask plex.tv for the addresses again and ask once more at the one that answers.
                val healed = plexHeal(account) ?: run {
                    if (e.message.orEmpty().let { it.contains("401") || it.contains("nauthorized", true) }) plexRejected = true
                    throw unwrap<Unit>(e)
                }
                try { body(core(), healed) } catch (e2: Throwable) { throw unwrap<Unit>(e2) }
            }
        }
    }

    /**
     * Plex self-healing (`PlexSignIn.bestRoute`), after a failed call and at the start for a stored public http address: the new
     * account when plex.tv knows an address that differs from the one that failed, otherwise `null`. The session keeps the new address, so the next call goes there at once; the Swift path stores it for good
     * (its own `sessionEvents`), the core's `AccountsModel.movePlexRoute` is for accounts the core itself holds.
     */
    private suspend fun plexHeal(failed: AccountRef): AccountRef? {
        val machine = failed.plexMachineId ?: return null
        val token = failed.plexAccountToken ?: return null
        val route = try {
            core().accountsModel(failed.deviceId, language)
                .plexSignIn(failed.deviceId, "1.0", "Android", android.os.Build.MODEL, android.os.Build.MODEL)
                .bestRoute(token, machine, failed.baseUrl)
        } catch (e: Throwable) { if (e is kotlinx.coroutines.CancellationException) throw e; AppLog.writeOut("[Kern] Plex-Adresse nicht erneuert: ${e.message}"); null } ?: return null
        if (route.uri == failed.baseUrl && route.token == failed.token) return null
        val healed = failed.copy(baseUrl = route.uri, token = route.token)
        synchronized(barrier) {
            // The session as stored, with the new address and token: the app keeps the bundle's newest address.
            sessionAt(route, failed, session, sessionJson)?.let {
                session = healed
                plexMoved = it
                sessionJson = it
            }
        }
        AppLog.writeOut("[Kern] Plex-Server hat die Adresse gewechselt, neue Route gesetzt")
        return healed
    }

    // ---- Home ----------------------------------------------------------------------------------------------------

    /**
     * **The core's own reloads, for the pages that read it one-shot.** The core counts, per account, how often the account's
     * lists went stale (the server socket reported a change from another device, a link that really dropped came back, a delete).
     * `listsStaleVersion` is the count now; `listsStaleAfter` resolves once it is past `seen` and ends when the caller is cancelled.
     */
    fun listsStaleVersion(): Long {
        val a = session ?: return 0L
        return core().listsStaleVersion(a).toLong()
    }

    suspend fun listsStaleAfter(seen: Long): Long {
        val a = session ?: kotlinx.coroutines.awaitCancellation()
        return core().listsStaleAfter(a, seen.toULong()).toLong()
    }

    fun startSelection(selected: String): CompletableFuture<String> =
        libFut({ it.startSelection(selected) }, { noCore("startSelection") })

    // ---- Library -------------------------------------------------------------------------------------------------

    fun libraryPage(library: String, art: String, sorting: String, filter: String, since: Long, count: Long): CompletableFuture<String> =
        acct({ c, a -> c.legacyLibraryPage(a, language, LegacyLibraryPageRequest(library, art, sorting, filter, since, count)) },
            { noCore("libraryPage") })

    fun genrePage(name: String, since: Long, count: Long): CompletableFuture<String> =
        acct({ c, a -> c.legacyGenrePage(a, language, name, since, count) }, { noCore("genrePage") })

    fun genres(): CompletableFuture<String> = acct({ c, a -> c.legacyGenres(a, language) }, { noCore("genres") })

    fun watchlist(genre: String, sorting: String, since: Long, count: Long): CompletableFuture<String> =
        acct({ c, a -> c.legacyWatchlist(a, language, genre, sorting, since, count) }, { noCore("watchlist") })

    fun sectionOffering(art: String, remembered: String): CompletableFuture<String> =
        libFut({ it.sectionOffering(art, remembered) }, { noCore("sectionOffering") })

    fun sectionPage(art: String, choice: String, sorting: String, filter: String, since: Long, count: Long): CompletableFuture<String> =
        libFut({ it.sectionPage(art, choice, sorting, filter, since, count) }, { noCore("sectionPage") })

    /** Where the grid reads its titles for the page's choice (the core's `section_source`); `null` for collections and playlists. */
    suspend fun sectionSource(art: String, choice: String): de.paulherter.swiftly.rustcore.ShelfSource? {
        val l = libOrNull() ?: return null
        return l.sectionSource(art, choice)
    }

    /** Every library of the server with its type, switched off or not (the facts of the libraries settings page); throws when the server does not answer. */
    suspend fun libraryViews(): List<de.paulherter.swiftly.rustcore.SettingsLibrary> {
        val l = libOrNull() ?: throw IllegalStateException("no core")
        // A mixed library comes without a type, and an empty kind is a type the core does not know: it had no switch (F-277).
        return l.libraryViews().map { if (it.kind.isEmpty()) it.copy(kind = "mixed") else it }
    }

    fun offeringLoad(): CompletableFuture<Void?> {
        val l = libOrNull() ?: return noCore("offeringLoad")
        return scope.future { l.offeringLoad(); null }
    }

    // The filter sheet of a list page (decades, languages, status), its pill and the pick: all in the core
    // (`LegacySection::filter_*`), the page only draws. The page's filter is ONE value: a status plus the narrowing
    // (`alle`, `ungesehen|j2010-2019|sdeu`), what `sectionPage` takes.

    /** The sheet is about to open: fetches the years and languages of this list, once per list. */
    fun filterLoad(art: String, choice: String): CompletableFuture<Void?> {
        val l = libOrNull() ?: return noCore("filterLoad")
        return scope.future { l.filterLoad(art, choice); null }
    }

    /** The rows and the pill for `filter`; `offered` are the status filters this page offers (raw values). */
    fun filterSheet(art: String, choice: String, filter: String, offered: List<String>): CompletableFuture<FilterSheetPart> {
        val l = libOrNull() ?: return noCore("filterSheet")
        val statuses = offered.mapNotNull { raw -> LibraryFilter.values().firstOrNull { statusRaw(it) == raw } }
        return scope.future { l.filterSheet(art, choice, filter, statuses) }
    }

    /** The filter value after a row was picked, `filter` itself without a core. */
    fun filterPick(filter: String, pick: FilterPick): String = libOrNull()?.filterPick(filter, pick) ?: filter

    /** What the pill shows; the plain status word without a core. */
    fun filterPill(filter: String): String = libOrNull()?.filterPill(filter) ?: Choices.text(Choices.filter, filter)

    /** The status part of a filter value (`alle`, `ungesehen`, ...), for the page's own "offered" check. */
    fun filterStatus(filter: String): String = libOrNull()?.filterStatus(filter) ?: filter

    private fun statusRaw(f: LibraryFilter) = when (f) {
        LibraryFilter.ALL -> "alle"
        LibraryFilter.BEGUN -> "angefangen"
        LibraryFilter.WATCHLIST -> "merkliste"
        LibraryFilter.UNWATCHED -> "ungesehen"
    }

    fun collections(art: String): CompletableFuture<String> = libFut({ it.collections(art) }, { noCore("collections") })
    fun playlists(art: String): CompletableFuture<String> = libFut({ it.playlists(art) }, { noCore("playlists") })
    fun playlistPage(id: String, art: String): CompletableFuture<String> = libFut({ it.playlistPage(id, art) }, { noCore("playlistPage") })
    fun playlistStart(id: String, art: String): CompletableFuture<String> = libFut({ it.playlistStart(id, art) }, { noCore("playlistStart") })
    fun collectionMosaic(id: String, art: String, height: Long): CompletableFuture<String> =
        libFut({ it.collectionMosaic(id, art, height) }, { noCore("collectionMosaic") })
    fun collectionPage(id: String, art: String, sorting: String, filter: String, since: Long, count: Long): CompletableFuture<String> =
        libFut({ it.collectionPage(id, art, sorting, filter, since, count) }, { noCore("collectionPage") })
    fun collectionsForTitle(id: String): CompletableFuture<String> = libFut({ it.collectionsForTitle(id) }, { noCore("collectionsForTitle") })

    // ---- Search --------------------------------------------------------------------------------------------------

    fun search(term: String): CompletableFuture<String> = acct({ c, a -> c.legacySearch(a, language, term, librariesOff()) }, { noCore("search") })

    // ---- Detail / series -----------------------------------------------------------------------------------------

    // ---- Page seed (no network, no await: the first frame of a page) ----------------------------------------------

    /** The title page's first frame from the core's stored copies; empty when nothing is stored or the Swift/Plex path answers. */
    fun titleSeed(id: String): String = rustOrNull()?.detail?.titleSeed(id).orEmpty()
    /** The player's top bar (title, meta, episode facts) of a stored title in the plan's keys, before the plan answers; empty without a copy. */
    fun playSeed(id: String): String = rustOrNull()?.detail?.playSeed(id).orEmpty()
    fun seriesSeed(id: String): String = rustOrNull()?.detail?.seriesSeed(id).orEmpty()
    fun episodesSeed(series: String, season: String): String = rustOrNull()?.detail?.episodesSeed(series, season).orEmpty()

    fun title(id: String): CompletableFuture<String> = dfut({ it.title(id) }, { it.title(id) }, { noCore("title") })
    fun series(id: String): CompletableFuture<String> = dfut({ it.series(id) }, { it.series(id) }, { noCore("series") })
    fun episodes(series: String, season: String): CompletableFuture<String> = dfut({ it.episodes(series, season) }, { it.episodes(series, season) }, { noCore("episodes") })
    /** The player's episode strip: as [episodes], without placeholders for missing episodes. */
    fun playerEpisodes(series: String, season: String): CompletableFuture<String> = dfut({ it.playerEpisodes(series, season) }, { it.playerEpisodes(series, season) }, { noCore("playerEpisodes") })
    fun titleField(id: String): CompletableFuture<String> = dfut({ it.titleField(id) }, { it.titleField(id) }, { noCore("titleField") })
    fun trailers(id: String, canOpenWeb: Boolean): CompletableFuture<String> = dfut({ it.trailers(id, canOpenWeb) }, { it.trailers(id, canOpenWeb) }, { noCore("trailers") })
    fun person(id: String): CompletableFuture<String> = dfut({ it.person(id) }, { it.person(id) }, { noCore("person") })
    fun episodeAfter(episode: String, series: String): CompletableFuture<String> = dfut({ it.episodeAfter(episode, series) }, { it.episodeAfter(episode, series) }, { noCore("episodeAfter") })
    fun shuffleStart(series: String): CompletableFuture<String> = dfut({ it.shuffleStart(series) }, { it.shuffleStart(series) }, { noCore("shuffleStart") })
    fun remember(id: String, an: Boolean): CompletableFuture<String> = dfut({ it.remember(id, an) }, { it.remember(id, an) }, { noCore("remember") })
    fun watched(id: String, an: Boolean): CompletableFuture<String> = dfut({ it.watched(id, an) }, { it.watched(id, an) }, { noCore("watched") })
    /** `{"lossless","methode"}` or `{}`; Plex still answers from the Swift side. */
    fun plan(id: String): CompletableFuture<String> = dfut({ it.plan(id) }, { it.plan(id) }, { noCore("plan") })
    fun fromContinueWatchingTake(id: String): CompletableFuture<String> = dfut({ it.fromContinueWatchingTake(id) }, { it.fromContinueWatchingTake(id) }, { noCore("fromContinueWatchingTake") })
    fun loadSelectionEpisodes(series: String, season: String): CompletableFuture<String> =
        dfut({ it.loadSelectionEpisodes(series, season) }, { it.loadSelectionEpisodes(series, season) }, { noCore("loadSelectionEpisodes") })
    /** The picture of the signed-in account, `null` without a session (Plex: the address plex.tv gave). */
    fun userImage(border: Long): String? = sessionJson?.let { legacyUserImage(it, border) }?.takeIf { it.isNotEmpty() }
    /** The poster of a library item (Plex: none here), `null` without a session; `tag` is the picture's version mark so a changed poster reloads. */
    fun itemImage(id: String, tag: String?, height: Int): String? {
        if (plex || id.isEmpty()) return null
        return legacyItemImage(sessionJson ?: return null, id, tag.orEmpty(), height.toLong()).takeIf { it.isNotEmpty() }
    }
    /** The logo of a library item by its version mark (`TileDetails.logoImageTag`), the poster's address with the other picture kind; `null` on Plex or without a mark. */
    fun logoImage(id: String, tag: String?, height: Int = 240): String? =
        tag?.takeIf { it.isNotEmpty() }?.let { itemImage(id, it, height) }?.replaceFirst("/Images/Primary", "/Images/Logo")
    fun subtitleFileStyleAdjustable(): Boolean = legacySubtitleFileStyleAdjustable(if (plex) "plex" else "jellyfin")

    fun metadataRefresh(id: String): CompletableFuture<String> = dfut({ it.metadataRefresh(id) }, { it.metadataRefresh(id) }, { noCore("metadataRefresh") })

    // ---- Player helpers --------------------------------------------------------------------------------------------

    private val holds by lazy { LegacyHoldCounters() }

    /** `Kern.delayPress`: how many steps a press on - or + counts for (a held button is faster). */
    fun delayPress(row: String): Long = holds.press(row)

    // ---- The open title (playback) ---------------------------------------------------------------------------------

    /** `Kern.subtitleLookReport`: with "keep the file's style" off the server hands ASS out as SRT. */
    fun subtitleLookReport(json: String) {
        val keep = runCatching { JSONObject(json).optBoolean("keepFileStyle", true) }.getOrDefault(true)
        synchronized(barrier) { serverExtractsText = !keep && !plex; anyPlayback()?.setServerExtractsText(serverExtractsText) }
    }

    /** `Kern.downloadsKnown`: the downloads list and the network state, for the next episode and the stored files. */
    fun downloadsKnown(list: String, folder: String, withoutNetwork: Boolean) {
        synchronized(barrier) { downloadsList = list; this.withoutNetwork = withoutNetwork; anyPlayback()?.setDownloads(list, withoutNetwork) }
    }

    private fun anyPlayback(): LegacyPlayback? = rust?.playback ?: plexPlay?.second

    /** The playback object of a Plex account (Plex title pages stay in `plexDetail`). */
    private fun plexPlaybackOrNull(): LegacyPlayback? {
        val account = session ?: return null
        if (!plex) return null
        plexPlay?.let { if (it.first == account) return it.second }
        return synchronized(barrier) {
            plexPlay?.takeIf { it.first == account }?.second ?: runCatching {
                core().legacyPlayback(account, language).also { it.playbackSelection(always, megabit); it.setDownloads(downloadsList, withoutNetwork) }
            }.onFailure { AppLog.writeOut("[Kern] Plex-Wiedergabe startet nicht: ${it.message}") }.getOrNull()?.also { plexPlay = account to it }
        }
    }

    /** The title that plays; before the open has finished (the player screen asks first) and after the stop, the account's own idle playback object. */
    private fun playing(): Plays? = current ?: (rustOrNull()?.playback ?: plexPlaybackOrNull())?.let { Plays(it) }

    private fun bitrateLimit(): Long = if (always || megabit <= 0) 1_000_000_000L else megabit * 1_000_000L

    // MARK: Continue here / play on (the core: `TakeoverCalls`; the Swift Kern only when the core object did not start)
    fun takeoverOfferings(): CompletableFuture<String> = if (plex) CompletableFuture.completedFuture("[]") else fut({ it.takeover.offerings() }, { noCore("takeoverOfferings") })
    fun handedOver(session: String, itemID: String, spot: Double, ownName: String): CompletableFuture<String> =
        if (plex) CompletableFuture.completedFuture(JSONObject().put("grund", "nichtVerbunden").put("ab", spot).toString()) else fut({ it.takeover.handedOver(session, itemID, spot, ownName, bitrateLimit()) }, { noCore("handedOver") })
    /** The server calls of "hand over" (a live channel goes through the core's `LiveTvVm.handOver`). */
    /** Pause or continue another device's session: `{"grund": ""}` or the reason it did not go out. */
    fun foreignPause(session: String, pause: Boolean): CompletableFuture<String> =
        if (plex) CompletableFuture.completedFuture("""{"grund":"nichtVerbunden"}""") else fut({ it.takeover.foreignPause(session, pause) }, { noCore("foreignPause") })
    /** Move another device's session to [seconds]; answer as [foreignPause]. */
    fun foreignSeek(session: String, seconds: Double): CompletableFuture<String> =
        if (plex) CompletableFuture.completedFuture("""{"grund":"nichtVerbunden"}""") else fut({ it.takeover.foreignSeek(session, seconds) }, { noCore("foreignSeek") })
    fun takeoverCalls(): de.paulherter.swiftly.rustcore.TakeoverCalls = rustOrNull()?.takeover ?: noCore("takeoverCalls")
    fun playTargets(): String = if (plex) "[]" else rustOrNull()?.takeover?.playTargets() ?: noCore("playTargets")
    fun playOn(itemID: String, deviceID: String, name: String, position: Double): CompletableFuture<String> =
        if (plex) CompletableFuture.completedFuture(JSONObject().put("grund", "nichtVerbunden").put("name", name).toString()) else fut({ it.takeover.playOn(itemID, deviceID, name, position) }, { noCore("playOn") })
    fun playHandOver(deviceID: String, name: String, position: Double): CompletableFuture<String> {
        if (plex) return CompletableFuture.completedFuture(JSONObject().put("grund", "nichtVerbunden").put("name", name).toString())
        val p = playing()?.playback
        val t = rustOrNull()?.takeover
        if (p == null || t == null) return noCore("playHandOver")
        return scope.future { t.playHandOver(p, deviceID, name, position) }
    }

    /**
     * `Kern.playbackOpen`. The Rust core plans the title unless a group plays (its steps and next episode live in the Swift
     * core), the account is Plex, or the Rust core does not start; every later call goes where the title opened.
     */
    fun playbackOpen(id: String, sourceID: String, inGroup: Boolean = false): CompletableFuture<String> {
        val r = (rustOrNull()?.playback ?: plexPlaybackOrNull())?.let { Plays(it) }
        if (r == null) { onRust = false; current = null; AppLog.writeOut("[Kern] Wiedergabe: Swift-Kern (kein Rust-Kern)"); return noCore("playbackOpen") }
        audioStartSet(r)
        return scope.future {
            try {
                val plan = r.playback.open(id, sourceID)
                current = r
                onRust = true
                AppLog.writeOut("[Kern] Wiedergabe: Rust-Kern ($id)")
                plan
            } catch (e: Throwable) {
                if (e !is kotlinx.coroutines.CancellationException) AppLog.writeOut("[Kern] Rust-Aufruf fehlgeschlagen: ${e.message}")
                throw unwrap<Unit>(e)
            }
        }
    }

    /** `Kern.playbackFromTheSlab`: a stored file plays before any server; the core builds the plan from the list entry. */
    fun playbackFromTheSlab(entries: String, path: String, image: String): String {
        val r = (rustOrNull()?.playback ?: plexPlaybackOrNull())?.let { Plays(it) } ?: noCore("playbackFromTheSlab")
        val plan = r.playback.openSlab(entries, path, image)
        current = r
        onRust = true
        AppLog.writeOut("[Kern] Wiedergabe: Rust-Kern (gespeicherte Datei)")
        return plan
    }

    /** `Kern.playbackLookUp`: what the server adds to a stored file's plan after the start (empty: nothing changed). */
    fun playbackLookUp(): CompletableFuture<String> = scope.future { playing()?.playback?.lookUp().orEmpty() }
    fun playbackPoint(since: Double) { playing()?.playback?.playbackPoint(since) ?: noCore("playbackPoint") }
    fun displayTime(position: Double, atPush: Boolean): Double = playing()?.playback?.displayTime(position, atPush) ?: noCore("displayTime")
    fun controlsChanged(opened: Boolean): String = playing()?.playback?.controlsChanged(opened) ?: noCore("controlsChanged")
    fun offeringClose(): Boolean = playing()?.playback?.offeringClose() ?: noCore("offeringClose")
    fun offeringPressed() { playing()?.playback?.offeringPressed() ?: noCore("offeringPressed") }
    /** Someone is there: the core's chain of automatic episodes starts again. */
    fun playbackPresent() { anyPlayback()?.playbackPresent() }
    /** The app lost the screen (restored after process death, activity stopped): no automatic episode until `playbackPresent`. */
    fun playbackScreenLost() { anyPlayback()?.playbackScreenLost() }
    /** The system reports memory pressure (`onTrimMemory`): the core drops what it can rebuild; answers how many caches reacted. */
    fun memoryWarning(level: Int): Int = core?.memoryWarning(level.toUByte())?.toInt() ?: 0
    fun nextAutomaticSet(on: Boolean) { anyPlayback()?.nextAutomaticSet(on) }
    // The sleep timer is the core's (minutes, end of the episode, the deadline in the tick): the page only sends the choice.
    fun sleepSet(minutes: Int?) { anyPlayback()?.sleepSet(minutes?.toUInt()) }
    fun sleepEndOfEpisode(tempo: Float) { anyPlayback()?.sleepEndOfEpisode(tempo) }
    fun sleepMinutes(): Int? = anyPlayback()?.sleepMinutes()?.toInt()
    fun sleepDeadlineMs(): Long? = anyPlayback()?.sleepDeadlineMs()
    fun sleepIsEnd(): Boolean = anyPlayback()?.sleepIsEnd() ?: false
    fun resumeTarget(position: Double, inGroup: Boolean): Double = playing()?.playback?.resumeTarget(position, inGroup) ?: noCore("resumeTarget")
    // The speed and subtitle-offset rows: the core builds them (the same builder as `PlayerVm.menu` on the other platforms).
    fun menu(tempo: Float, offsetMs: Long): PlayerMenu = playing()?.playback?.menu(tempo, offsetMs) ?: noCore("menu")
    fun menuOffsetStep(offsetMs: Long, stepMs: Int): Long = playing()?.playback?.menuOffsetStep(offsetMs, stepMs) ?: noCore("menuOffsetStep")
    fun menuOffsetRemembered(memory: String, title: String): Long? = playing()?.playback?.menuOffsetRemembered(memory, title)
    fun menuOffsetRemember(memory: String, title: String, offsetMs: Long): String =
        playing()?.playback?.menuOffsetRemember(memory, title, offsetMs) ?: memory
    fun prebufferDue(position: Double, duration: Double, networkFavorable: Boolean): Boolean =
        playing()?.playback?.prebufferDue(position, duration, networkFavorable) ?: noCore("prebufferDue")
    fun episodePrepare(): CompletableFuture<Void?> {
        val r = playing() ?: return noCore("episodePrepare")
        return scope.future { r.playback.episodePrepare(); null }
    }
    /** The watch-time counter of the support screen (`Support.watchSave`). */
    private val supportWatch by lazy { de.paulherter.swiftly.rustcore.LegacySupportWatch() }
    fun supportWatchBegin(usage: String) = supportWatch.begin(usage)
    fun supportWatchTake(usage: String, force: Boolean): String = supportWatch.take(usage, force)
    fun playbackTick(duration: Double, position: Double, showsImage: Boolean, running: Boolean, hasAudioTracks: Boolean, atPush: Boolean, autoSkip: Boolean): String {
        supportWatch.progress(running && showsImage && !atPush, System.currentTimeMillis())
        val r = playing() ?: return noCore("playbackTick")
        return r.playback.playbackTick(LegacyTickReading(duration, position, showsImage, running, hasAudioTracks, atPush, autoSkip))
    }
    fun runStateReported(running: Boolean, position: Double) { playing()?.playback?.runStateReported(running, position) }
    fun jumpReported(target: Double): String = playing()?.playback?.jumpReported(target) ?: noCore("jumpReported")
    fun backgroundReport(position: Double, paused: Boolean) { playing()?.playback?.backgroundReport(position, paused) }

    fun playbackEnd(position: Double): CompletableFuture<String> {
        supportWatch.stopped(System.currentTimeMillis())
        val r = playing() ?: return noCore("playbackEnd")
        return scope.future {
            val answer = r.playback.playbackEnd(position)
            onRust = false
            answer
        }
    }
    /** What the start's audio choice rests on, handed to the core before each plan (language setting, device language, remembered tracks). */
    private fun audioStartSet(r: Plays) {
        runCatching {
            r.playback.setAudioStart(app.settings.audioLanguage, java.util.Locale.getDefault().toLanguageTag(), app.store.rememberValue(AUDIO_JE_TITLE) ?: "{}")
        }
    }
    fun qualitySwitch(position: Double): CompletableFuture<String> {
        val r = playing() ?: return noCore("qualitySwitch")
        audioStartSet(r)
        return scope.future { r.playback.qualitySwitch(position) }
    }
    /** The decoder refused the open title at the start: the core plans it again as a server transcode (once per title). */
    fun decoderRetry(position: Double): CompletableFuture<String> {
        val r = playing() ?: return noCore("decoderRetry")
        audioStartSet(r)
        return scope.future { r.playback.decoderRetry(position) }
    }
    fun episodeSwitch(id: String, position: Double): CompletableFuture<String> {
        val r = playing() ?: return noCore("episodeSwitch")
        audioStartSet(r)
        return scope.future { r.playback.episodeSwitch(id, position) }
    }

    /** The subtitle (server stream index) to switch on at the next load of this title; `null` takes the order back. */
    fun orderSubtitle(id: String, index: Long?) { playing()?.playback?.orderSubtitle(id, index) ?: noCore("orderSubtitle") }
    fun subtitleFiles(): String = playing()?.playback?.subtitleFiles() ?: noCore("subtitleFiles")
    fun subtitleAttributeSet(index: Long, attribute: String) { playing()?.playback?.subtitleAttributeSet(index, attribute) ?: noCore("subtitleAttributeSet") }
    /** `deviceLanguage`: the language of the device as a tag (`Locale.getDefault().toLanguageTag()`), empty when unknown. */
    fun tracksSelect(audio: String, subtitle: String, audioNow: Long, audioWish: String, subtitlePreference: String, automatic: Boolean,
                     audioMemory: String, subtitleMemory: String, deviceLanguage: String): String =
        playing()?.playback?.tracksSelect(LegacyTracksSelect(audio, subtitle, audioNow, audioWish, subtitlePreference, automatic, audioMemory, subtitleMemory, deviceLanguage))
            ?: noCore("tracksSelect")
    fun openSubtitle(subtitle: String): Long = playing()?.playback?.openSubtitle(subtitle) ?: noCore("openSubtitle")
    fun audioFromHand(audio: String, id: Long, memory: String): String = playing()?.playback?.audioFromHand(audio, id, memory) ?: noCore("audioFromHand")
    fun subtitleFromHand(subtitle: String, id: Long, memory: String): String = playing()?.playback?.subtitleFromHand(subtitle, id, memory) ?: noCore("subtitleFromHand")
    /** The server's audio tracks of the open title, `[{"index","text","current"}]`; `[]` for a copy on the device. */
    fun audioServerList(): String = playing()?.playback?.audioServerList() ?: "[]"
    /** The player's track id that is the server's track `index`, or -1 when the player has none for it. */
    fun audioPlayerTrack(audio: String, index: Long): Long = playing()?.playback?.audioPlayerTrack(audio, index) ?: -1L
    /** The viewer picked a track the player cannot switch to: the next plan asks the server for it. Returns the new memory. */
    fun audioReloadOrder(index: Long, memory: String): String = playing()?.playback?.audioReloadOrder(index, memory) ?: memory
    fun trackNames(audio: String, subtitle: String): String = playing()?.playback?.trackNames(audio, subtitle) ?: noCore("trackNames")

    fun chapterLoad(): CompletableFuture<Long> {
        val r = playing() ?: return noCore("chapterLoad")
        return CompletableFuture.completedFuture(r.playback.chapterLoad())
    }
    fun chapterBar(duration: Double, width: Double, minWidth: Double, gap: Double): String =
        current?.playback?.chapterBar(duration, width, minWidth, gap) ?: """{"stuecke":[],"fang":[]}"""
    fun chapterList(at: Double): String =
        current?.playback?.chapterList(at) ?: """{"titel":"Kapitel","nummerTitel":"Kapitel %lld","kapitel":[]}"""
    fun chapterName(at: Double): String = current?.playback?.chapterName(at) ?: ""
    fun chapterPiece(share: Double, duration: Double, width: Double, minWidth: Double): Long =
        current?.playback?.chapterPiece(share, duration, width, minWidth) ?: -1L
    fun trickplayDetail(): CompletableFuture<String> {
        val r = playing() ?: return noCore("trickplayDetail")
        return CompletableFuture.completedFuture(r.playback.trickplayDetail())
    }
    fun trickplayAddress(width: Long, sheet: Long): CompletableFuture<String> {
        val r = playing() ?: return noCore("trickplayAddress")
        return CompletableFuture.completedFuture(r.playback.trickplayAddress(width, sheet))
    }
    fun firstFrameVideoCodec(): String = playing()?.playback?.firstFrameVideoCodec() ?: noCore("firstFrameVideoCodec")
    /** `Kern.techTick`: a measurement point from VLC's counters (the core keeps the previous one). */
    fun techTick(
        hasRead: Long, unpacked: Long, shown: Long, discarded: Long, videoBlocks: Long, audioBlocks: Long, audioPlay: Long,
        audioLost: Long, damaged: Long, jumps: Long, spot: Double, running: Boolean,
    ): String = playing()?.playback?.techTick(LegacyTechCounters(hasRead, unpacked, shown, discarded, videoBlocks, audioBlocks, audioPlay, audioLost, damaged, jumps, spot, running))
        ?: noCore("techTick")

    fun techFixed(measure: Boolean): String = playing()?.playback?.techFixed(measure) ?: noCore("techFixed")

    /** `Kern.fileTracksSet`: the real tracks of the stored file that plays, so the tech badge describes the file (ignored for a streamed title). */
    fun fileTracksSet(t: PlayerEngine.FileTracks, size: Long) {
        playing()?.playback?.fileTracksSet(LegacyFileTracks(t.videoCodec, t.width.toLong(), t.height.toLong(), t.frameRate, t.audioCodec,
            t.channels.toLong(), t.language, size))
    }

    /** What the stops since the last pickup mean for the downloads and the catch-up reports (the core's rules). */
    fun stoppsProcess(store: String, list: String, nextAuto: Boolean): String =
        legacyStopsProcess(store, list, nextAuto, anyPlayback()?.stopsTake().orEmpty())

    /** The playback's log rows since the last pickup. */
    fun logFetch(): String = anyPlayback()?.logFetch().orEmpty()

    // ---- Watching together, the control channel (the group's flow is the core's `SyncPlayModel`) -------------------------

    /** The Rust glue for this account, or `null` when the Swift core answers (Plex, Emby, no session, a start failure). */
    private fun sp(): RustSyncPlay? {
        val r = rustOrNull() ?: return null
        if (r.account.serverKind != ServerKind.JELLYFIN) return null
        r.syncPlay?.let { return it }
        return synchronized(barrier) {
            r.syncPlay ?: runCatching {
                RustSyncPlay(r.core, r.account, language, userName.ifEmpty { null }, scope,
                    titleExists = { id -> runCatching { r.detail.title(id) }.isSuccess },
                    ordered = { id, audio, subtitle -> r.playback.setOrdered(id, audio, subtitle) },
                    log = { AppLog.writeOut("[Gemeinsam] $it") })
            }.onFailure { AppLog.writeOut("[Kern] SyncPlay startet nicht: ${it.message}") }.getOrNull()?.also { r.syncPlay = it }
        }
    }

    /**
     * Accounts without SyncPlay and remote control (Emby, Plex: `ServerCapability` lacks both): the old core waited for events
     * that never came. The waits stay pending until the account ends (`remoteControlEnd`), then they fail and the loops ask again.
     */
    private val idleWaits = java.util.concurrent.CopyOnWriteArrayList<CompletableFuture<*>>()
    @Suppress("UNCHECKED_CAST")
    private fun <T> idle(): CompletableFuture<T> = CompletableFuture<T>().also { f -> idleWaits.add(f); f.whenComplete { _, _ -> idleWaits.remove(f) } }
    private fun idleEnd() { idleWaits.toList().forEach { it.completeExceptionally(java.util.concurrent.CancellationException("account ended")) } }

    private fun <T> spFuture(body: suspend (RustSyncPlay) -> T, none: () -> CompletableFuture<T>): CompletableFuture<T> {
        val s = sp() ?: return none()
        return scope.future { body(s) }
    }

    fun syncPlayStatus(to: Long): CompletableFuture<String> = spFuture({ it.status(to) }, { idle() })
    fun syncPlayRequest(): CompletableFuture<String> = spFuture({ it.request() }, { idle() })
    fun syncPlayOfferingsAsk(): CompletableFuture<Void?> = spFuture<Void?>({ it.offeringsAsk(); null }, { CompletableFuture.completedFuture(null) })
    fun syncPlayCreate(name: String, title: String): CompletableFuture<Boolean> = spFuture({ it.create(name, title) }, { CompletableFuture.completedFuture(false) })
    fun syncPlayJoin(group: String): CompletableFuture<Boolean> = spFuture({ it.join(group) }, { CompletableFuture.completedFuture(false) })
    fun syncPlayAgainJoin(): CompletableFuture<Void?> = spFuture<Void?>({ it.rejoin(); null }, { CompletableFuture.completedFuture(null) })
    fun syncPlayConnect(title: String): CompletableFuture<Long> = spFuture({
        it.connect(title).also { mark -> if (mark > 0) rust?.playback?.setWithoutNext(true) }
    }, { CompletableFuture.completedFuture(0L) })
    fun syncPlayDetach(mark: Long) {
        val s = sp() ?: return
        s.detach(mark); rust?.playback?.setWithoutNext(false)
    }
    fun syncPlayTick(mark: Long, title: String, ready: Boolean, spot: Double, running: Boolean) {
        sp()?.tick(mark, title, ready, spot, running)
    }
    fun syncPlayStep(mark: Long): CompletableFuture<String> = spFuture({ it.step(mark) }, { CompletableFuture.completedFuture("") })
    fun syncPlayPleaseToggle(running: Boolean) { sp()?.pleaseToggle(running) }
    fun syncPlayPleaseTitle(title: String) { sp()?.pleaseTitle(title) }
    fun syncPlayPleaseJump(seconds: Double) { sp()?.pleaseJump(seconds) }

    /** Swiftly Connect was switched: the server hears it at once, not with the next report. */
    fun connectReport(on: Boolean): CompletableFuture<Void?> =
        sp()?.let { s -> scope.future<Void?> { s.connectReport(on); null } } ?: CompletableFuture.completedFuture(null)

    fun remoteControlStart(): CompletableFuture<Void?> =
        sp()?.let { s -> scope.future<Void?> { s.controlStart(app.settings.swiftlyConnect); null } } ?: CompletableFuture.completedFuture(null)
    fun remoteControlEnd(): CompletableFuture<Void?> {
        val s = rust?.syncPlay
        if (s != null) s.controlEnd()
        idleEnd()
        return CompletableFuture.completedFuture(null)
    }
    fun remoteCommands(): String = sp()?.commandsTake() ?: "[]"
    fun handoffTargetTake(): String = sp()?.hintTake() ?: ""
    fun playOrderWait(): CompletableFuture<String> = spFuture({ it.orderWait() }, { idle() })

    // ---- Settings sync -------------------------------------------------------------------------------------------

    /** One run of the settings sync for the profile of [session] (the stored session JSON), which may not be the current one (any more). */
    suspend fun profileSyncRun(session: String, store: SettingsStore, suffix: String, key: String, seerr: ProfileSyncSeerr, now: Double): ProfileSyncRound {
        val account = accountOf(JSONObject(session))
        // Display preferences are Jellyfin's: nothing to compare on Plex.
        if (account.serverKind == ServerKind.PLEX) return ProfileSyncRound(ProfileSyncRan.NOTHING, null)
        return withContext(Dispatchers.IO) { core().profileSyncModel(account, language, store, suffix, key).run(seerr, now) }
    }

    /** What the server's copy of the synced settings holds, by synced name; nothing is written there or here. `null`: no answer. */
    suspend fun profileSyncRead(session: String): Map<String, String>? {
        val account = accountOf(JSONObject(session))
        // Without values and a change time of its own the core's run has nothing to send.
        return when (val got = withContext(Dispatchers.IO) { core().settingsSyncModel(account, language).run(emptyList(), null, false, 0.0) }) {
            is SettingsSyncOutcome.Apply -> got.values.associate { it.name to it.value }
            is SettingsSyncOutcome.Nothing -> emptyMap()
            else -> null
        }
    }

    // ---- Downloads (the server calls; the queue is the core's `DownloadsVm`) -----------------------------------------

    fun downloadItem(ids: Array<String>): CompletableFuture<String> =
        dfut({ it.downloadItem(ids.toList()) }, { it.downloadItem(ids.toList()) }, { noCore("downloadItem") })
    /** The sound a download starts on follows the start language rule: the settings first, then the language of the device (not of the app). */
    fun downloadAudioOptions(ids: Array<String>, preferred: String): CompletableFuture<String> {
        val device = java.util.Locale.getDefault().toLanguageTag()
        return dfut({ it.downloadAudioOptions(ids.toList(), preferred, language, device) }, { it.downloadAudioOptions(ids.toList(), preferred, language, device) }, { noCore("downloadAudioOptions") })
    }
    fun downloadWithAudio(list: String, choice: String): String =
        rustOrNull()?.detail?.downloadWithAudio(list, choice, language) ?: plexDetailOrNull()?.downloadWithAudio(list, choice, language) ?: noCore("downloadWithAudio")
    fun downloadHeaderImage(series: String, width: Long): CompletableFuture<String> =
        dfut({ it.downloadHeaderImage(series, width) }, { it.downloadHeaderImage(series, width) }, { noCore("downloadHeaderImage") })
    // ---- Server search, public users, Quick Connect, sign-in and adding a server: the core's, in the old JSON ----

    @Volatile private var loginObject: LegacyLogin? = null
    private fun login(): LegacyLogin = loginObject ?: synchronized(barrier) {
        loginObject ?: core().accountsModel(app.store.devicesIdentifier().lowercase(), language).legacyLogin().also { loginObject = it }
    }
    private fun <T> loginCall(body: suspend (LegacyLogin) -> T): CompletableFuture<T> = scope.future {
        try { body(login()) } catch (e: Throwable) { throw unwrap<Unit>(e) }
    }
    /** The HTTP status of the last failed sign-in call, read once (null when it was no HTTP answer). */
    fun takeFailedStatus(): Int? = loginObject?.takeFailedStatus()?.toInt()
    /** The typed reason of the last failed address check or sign-in, read once (null when it had none). */
    fun takeFailedError(): de.paulherter.swiftly.rustcore.LoginFlowError? = loginObject?.takeFailedError()
    fun serverInfo(): CompletableFuture<String> = loginCall { it.serverInfo() }
    fun serverSearchPause(): Long = login().serverSearchPause()
    fun serverSearch(known: String, except: String): CompletableFuture<String> =
        loginCall { it.serverSearch(AndroidDatagramHost(), AndroidDatagramHost.interfaces(), known, except) }
    fun publicUser(newServer: Boolean): CompletableFuture<String> = loginCall { it.publicUser(newServer) }
    fun onboardingConnect(address: String, headers: String): CompletableFuture<String> = loginCall { it.onboardingConnect(address, headers) }
    fun onboardingCancel() { loginObject?.onboardingCancel() }
    /** Seerr signs in with this account without asking: the password waits for [SwiftlyApplication.sessionRecord], which knows the account's address. */
    private fun CompletableFuture<String>.remembering(user: String, password: String): CompletableFuture<String> = thenApply { session ->
        app.typedPassword = if (password.isEmpty()) null else TypedPassword(session, user, password)
        session
    }
    fun onboardingSignIn(user: String, password: String): CompletableFuture<String> = loginCall { it.onboardingSignIn(user, password) }.remembering(user, password)
    fun embySignIn(user: String, password: String): CompletableFuture<String> = loginCall { it.embySignIn(user, password) }.remembering(user, password)
    /** Remembers a server checked elsewhere as the one being added (the Emby check does it itself now). */
    fun onboardingRemember(address: String, emby: Boolean) { runCatching { login().onboardingRemember(address, emby) } }
    /** The address check that makes the server the connected one, then [signIn] goes there. */
    fun linkUp(address: String, headers: String): CompletableFuture<String> = loginCall { it.linkUp(address, headers) }
    fun signIn(user: String, password: String): CompletableFuture<String> = loginCall { it.signIn(user, password) }.remembering(user, password)
    /** The answer to the core's `InsecureServer` question; the core remembers it for that server on this device. */
    fun insecureAnswer(address: String, allow: Boolean) { runCatching { login().insecureAnswer(address, allow) } }
    fun embyCheck(address: String, headers: String): CompletableFuture<String> = loginCall { it.embyCheck(address, headers) }
    /** Approves another device's Quick Connect code: empty is done, otherwise the sentence to show. */
    fun quickConnectShare(code: String): CompletableFuture<String> = loginCall { it.quickConnectShare(code) }
    /** `false` only when the server refused the token. */
    fun sessionApplies(): CompletableFuture<Boolean> = loginCall { it.sessionApplies() }
    fun signOff(): CompletableFuture<Unit> = loginCall { it.signOff() }
    fun quickConnectStart(newServer: Boolean): CompletableFuture<String> = loginCall { it.quickConnectStart(newServer) }
    fun quickConnectWait(newServer: Boolean): CompletableFuture<String> = loginCall { it.quickConnectWait(newServer) }
    fun quickConnectRest(): Long = loginObject?.quickConnectRest() ?: 0L
    fun quickConnectWaitEnd(code: String) { loginObject?.quickConnectWaitEnd(code) }
    fun quickConnectSignIn(newServer: Boolean): CompletableFuture<String> = loginCall { it.quickConnectSignIn(newServer) }

    /**
     * u7-1b: the saved accounts the core could not read, from the core alone (no rule here): the sentence naming every
     * server, and one row per server with its own address and second line (F-52). Empty `rows` when all could be read. The
     * accounts of this app live in its own list, so the core hears which servers those are. Blocking (reads the secret
     * store): call it off the main thread.
     */
    fun unreadableAccounts(): UnreadableAccounts {
        val m = core().accountsModel(app.store.devicesIdentifier().lowercase(), language)
        m.reload()
        fun raw(k: ServerKind) = when (k) { ServerKind.EMBY -> "emby"; ServerKind.PLEX -> "plex"; else -> "jellyfin" }
        val signedIn = org.json.JSONArray(app.store.accounts?.let { KernRules.bundleOverview(it) } ?: "[]")
        val elsewhere = (0 until signedIn.length()).map { signedIn.getJSONObject(it) }.map { SignedInServer(coreKind(it.getString("art")), it.getString("adresse")) }
        val rows = m.signInRows(elsewhere).map { SignInAgainRow(raw(it.kind), it.serverUrl.ifEmpty { null }, it.userName.ifEmpty { null }, it.under) }
        return UnreadableAccounts(m.unreadableNotice(), rows)
    }

    /** The core's start state (u7-5 round 2): nobody can be used, but servers need a new sign-in. Blocking: off the main thread. */
    fun startNeedsSignIn(): Boolean {
        val m = core().accountsModel(app.store.devicesIdentifier().lowercase(), language)
        m.reload()
        return m.startNeedsSignIn()
    }

    private fun coreKind(raw: String): ServerKind = when (raw) { "emby" -> ServerKind.EMBY; "plex" -> ServerKind.PLEX; else -> ServerKind.JELLYFIN }

    /** The server refused the token of an account of this kind (`emby`, `plex`, `jellyfin`): the core lists that server as needing a new sign-in, also after a restart. Blocking. */
    fun markRevoked(kind: String, serverUrl: String = "", userName: String = "") {
        val m = core().accountsModel(app.store.devicesIdentifier().lowercase(), language)
        m.reload()
        m.noteRefused(coreKind(kind), serverUrl, userName)
    }

    /** Someone signed in: the rows of these addresses (the one signed in at, the one the tapped row named) are done. Blocking. */
    fun forgetSignIn(kind: String, addresses: List<String>) {
        val m = core().accountsModel(app.store.devicesIdentifier().lowercase(), language)
        m.reload()
        addresses.forEach { m.forgetSignIn(coreKind(kind), it) }
    }

    // ---- Plex sign-in: the core's steps in the old JSON; one flow object, built on first use (off the main thread) ----

    @Volatile private var plexFlow: LegacyPlexSignIn? = null
    /** Stands in for plex.tv (tests and debug builds only); `null` is the real one. */
    @Volatile var plexBaseUrl: String? = null

    /** Debug builds only: the address the `testPlexFixture` launch extra put into the environment (this flow takes its base as an argument and never read the variable). */
    private fun debugPlexFixture(): String? =
        if (de.paulherter.swiftly.BuildConfig.DEBUG) runCatching { android.system.Os.getenv("SWIFTLY_PLEX_FIXTURE") }.getOrNull()?.takeIf { it.isNotBlank() } else null

    private fun plexFlow(): LegacyPlexSignIn = plexFlow ?: synchronized(barrier) {
        plexFlow ?: core().accountsModel(app.store.devicesIdentifier().lowercase(), language)
            .legacyPlexSignIn(app.store.devicesIdentifier().lowercase(), SwiftlyApplication.BuildConfigVersion, "Android", android.os.Build.MODEL, android.os.Build.MODEL, plexBaseUrl ?: debugPlexFixture())
            .also { plexFlow = it }
    }
    private fun <T> plexCall(body: suspend (LegacyPlexSignIn) -> T): CompletableFuture<T> = scope.future {
        try { body(plexFlow()) } catch (e: Throwable) { throw unwrap<Unit>(e) }
    }
    fun plexStartTv(): CompletableFuture<String> = plexCall { it.startTv() }
    fun plexPoll(): CompletableFuture<String> = plexCall { it.poll() }
    fun plexPickProfile(id: String, pin: String): CompletableFuture<String> = plexCall { it.pickProfile(id, pin) }
    fun plexServers(): CompletableFuture<String> = plexCall { it.servers() }
    fun plexPickServer(id: String): CompletableFuture<String> = plexCall { it.pickServer(id) }
    fun plexReset() { plexFlow?.reset() }
    /** The arrow at the top: an answer still on its way (a connect, a profile switch) is dropped and saves nothing. */
    fun plexBack() { plexFlow?.back() }

    fun watchers(id: String): CompletableFuture<String> =
        if (plex) CompletableFuture.completedFuture("absent") else fut({ it.detail.watchers(id) }, { noCore("watchers") })
    fun pendingSubmit(store: String): CompletableFuture<String> =
        if (plex) CompletableFuture.completedFuture("[]") else fut({ it.detail.pendingSubmit(store) }, { noCore("pendingSubmit") })
}

/** What the core says about accounts it could not read (u7-1b); `notice` is null when all could be read. */
data class UnreadableAccounts(val notice: String?, val rows: List<SignInAgainRow>)

/** One server that needs a new sign-in: its kind (`raw` name), the address and user name the core kept (`null` when unknown, never a password), the second line. */
data class SignInAgainRow(val kind: String, val address: String?, val user: String?, val under: String)

/**
 * The profile's switch "Anfragen (Bereich)" stands when the server kind has Seerr (iPhone `SeerrModel.requestsOffered`). A Swiftly
 * Engine has it once it says that requests work there; until its first answer only with a Seerr of one's own ([own]). Elsewhere it
 * does not matter whether anyone is signed in to Seerr.
 */
internal fun requestsOffered(core: de.paulherter.swiftly.rustcore.Core, account: AccountRef?, own: () -> Boolean = { false }): Boolean =
    core.legacyCan(account?.serverKind ?: ServerKind.JELLYFIN, "seerr") &&
        (account == null || core.serverFacts(account).let { it.requestsEnabled && (it.requestsKnown || own()) })
