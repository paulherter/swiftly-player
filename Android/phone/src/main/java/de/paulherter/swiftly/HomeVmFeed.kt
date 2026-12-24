package de.paulherter.swiftly

import de.paulherter.swiftly.rustcore.AccountRef
import de.paulherter.swiftly.rustcore.Badge
import de.paulherter.swiftly.rustcore.Core
import de.paulherter.swiftly.rustcore.HomeIntent
import de.paulherter.swiftly.rustcore.HomeLibraryChoice
import de.paulherter.swiftly.rustcore.HomePrefs
import de.paulherter.swiftly.rustcore.HomeVm
import de.paulherter.swiftly.rustcore.ImageKind
import de.paulherter.swiftly.rustcore.RailKind
import de.paulherter.swiftly.shared.Texts
import de.paulherter.swiftly.shared.translated
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull
import org.json.JSONArray
import org.json.JSONObject
import de.paulherter.swiftly.rustcore.Rail as CoreRail
import de.paulherter.swiftly.rustcore.Status as CoreStatus
import de.paulherter.swiftly.rustcore.Tile as CoreTile
import de.paulherter.swiftly.rustcore.TileDetails

/**
 * **The Home rows from the core's `HomeVm`, the model the iPhone and the Apple TV read**, for the phone and the TV (`HomePageModel.loadRust` / `HomeModel` in SwiftlyCore).
 * The core decides what a row holds, among others the one small-library row ("Deine Mediathek") that takes the place of the
 * split "new" rows on a small server. The page keeps its own `Rail`/`Tile` shapes; this only moves the core's rails into them.
 */
internal object HomeVmFeed {
    class Answer(val rails: List<Rail>, val failure: String?) {
        /** The core could not reach the server (the old `gestoert`). */
        val disturbed: Boolean get() = failure != null
    }

    /** What the page asks for, read from the settings: which rows the user chose, moved and switched off. */
    class Wish(val prefs: HomePrefs, val libraries: List<HomeLibraryChoice> = emptyList(), val order: List<String> = emptyList(),
               val librariesOff: List<String> = emptyList(), val hidden: Set<String> = emptySet(), val downloaded: List<String> = emptyList())

    private class Held(val core: Core, val account: AccountRef, val prefs: HomePrefs, val vm: HomeVm)
    @Volatile private var cached: Held? = null

    private fun prefs(e: Settings) = HomePrefs(e.newAccessDisconnected, e.genreChips, e.startGenres, !e.nextUpRewatching,
                                               e.nextUpMaxDays.toLong(), e.continueAndNextUpOneRow)

    fun wish(app: SwiftlyApplication): Wish {
        val e = app.settings
        return Wish(prefs(e), e.startLibraries.map { HomeLibraryChoice(it.id, it.name, it.collection) }, startOrderEffective(app),
                    app.rk.librariesOff(), e.startOut.toSet(), app.downloads.homeItems().toList())
    }

    /** One model per account and settings, as `RustHomeFeed.model(for:prefs:)` keeps it on iOS. Off the main thread. */
    @Synchronized
    private fun model(core: Core, account: AccountRef, prefs: HomePrefs): HomeVm {
        cached?.let { if (it.core === core && it.account == account && it.prefs == prefs) return it.vm }
        return core.homeVmWith(account, Texts.language, prefs).also { cached = Held(core, account, prefs, it) }
    }

    private fun model(app: SwiftlyApplication): HomeVm? = app.rk.account()?.let { model(app.rk.core(), it, prefs(app.settings)) }

    /**
     * The core's facts line per title ("2015 · Drama", "2020 · 2 Staffeln · Krimi") for the TV header zone, one request for
     * every id (`HomeVm.tileDetailsMany`, tvOS `HomePageModel.enrichForHeader`). Empty when the server cannot be asked.
     */
    suspend fun factsLines(app: SwiftlyApplication, ids: List<String>): Map<String, String> =
        tileDetails(app, ids).filterValues { it.detailsLine.isNotBlank() }.mapValues { it.value.detailsLine }

    /** The same request with everything the TV header zone reads: facts line, description, stars and age rating. */
    suspend fun tileDetails(app: SwiftlyApplication, ids: List<String>): Map<String, TileDetails> = withContext(Dispatchers.IO) {
        if (ids.isEmpty()) return@withContext emptyMap()
        val vm = model(app) ?: return@withContext emptyMap()
        val answer = runCatching { vm.tileDetailsMany(ids) }
        answer.exceptionOrNull()?.let { AppLog.writeOut("[Start] Angaben nicht geladen: ${it.message}") }
        answer.getOrNull().orEmpty().associateBy { it.id }
            .also { AppLog.writeOut("[Start] Angaben fuer ${it.size} von ${ids.size} Titeln") }
    }

    /**
     * What the TV header's zone knows without the server: the facts of the last answers, from the core's store (tvOS
     * `HomePageModel.adoptRustNow`). The server's answer replaces them.
     */
    suspend fun keptDetails(app: SwiftlyApplication): Map<String, TileDetails> = withContext(Dispatchers.IO) {
        runCatching { model(app)?.cachedTileDetails() }.getOrNull().orEmpty().associateBy { it.id }
    }

    /** Loads until the core's status settles (`HomeModel.loadSettled`): ready and not refreshing, offline or signed out. */
    suspend fun load(app: SwiftlyApplication): Answer = withContext(Dispatchers.IO) {
        load(app.rk.core(), app.rk.account() ?: throw IllegalStateException("home"), wish(app))
    }

    /** The same without the app around it: core, account and wish in, rows out. */
    suspend fun load(core: Core, account: AccountRef, wish: Wish): Answer = withContext(Dispatchers.IO) {
        val vm = model(core, account, wish.prefs)
        vm.setStartLibraries(wish.libraries)
        vm.setRowOrder(wish.order)
        vm.setLibrariesOff(wish.librariesOff)
        vm.setDownloaded(wish.downloaded)
        var seen = vm.version()
        vm.send(HomeIntent.Load)
        withTimeoutOrNull(90_000) {
            while (true) {
                val now = vm.status()
                val settled = when (now.status) {
                    CoreStatus.READY -> !now.refreshing
                    CoreStatus.OFFLINE, CoreStatus.SIGNED_OUT -> true
                    CoreStatus.LOADING -> false
                }
                if (settled) break
                seen = vm.changed(seen).version
            }
        }
        val failure = failureWord(vm.load().load) ?: if (vm.status().status == CoreStatus.SIGNED_OUT) "abgelehnt" else null
        Answer(rails(vm, wish), failure)
    }

    /** The wide picture of a title on the page for the TV's backdrop (tvOS `rustHeroURL`), or `null`. Reads memory only. */
    fun heroImage(id: String): String? = cached?.vm?.heroImage(id, 1600u)?.address

    private fun rails(vm: HomeVm, wish: Wish): List<Rail> =
        vm.rails().rails.mapNotNull { r ->
            // The small-library row stands where the first "new" row would (iOS `HomeView` draws it in that row's case).
            val id = if (r.id == SMALL_ROW) (if (wish.prefs.disconnected) "neueFilme" else "neuzugaenge") else r.id
            // The rows switched off (`startAus`); the anime row follows the new series row (the Mac's `fixedRails`).
            if ((if (id == "neueAnime") "neueSerien" else id) in wish.hidden) return@mapNotNull null
            val tiles = vm.tiles(r.id, 0u, r.count).ifEmpty { r.tiles }
            railOf(r, id, tiles)
        }

    private fun railOf(r: CoreRail, id: String, tiles: List<CoreTile>): Rail {
        val key = r.titleKey.ifEmpty { null }
        val jumpArt = when (r.kind) { RailKind.NEW_MOVIES -> "movies"; RailKind.NEW_SERIES -> "tvshows"; else -> null }
        return Rail(key?.let { translated(it) } ?: r.title, key, r.kind == RailKind.CONTINUE_WATCHING,
                    tiles.map { tileOf(it, r.kind) },
                    library = r.id.takeIf { it.startsWith("library:") }?.removePrefix("library:"),
                    jumpArt = jumpArt, jumpSorting = jumpArt?.let { "neueste" }, id = id)
    }

    private fun tileOf(t: CoreTile, kind: RailKind): Tile {
        var mark: String? = null
        var count = 0
        for (b in t.badges) when (b) {
            is Badge.Watched -> { mark = "gesehen"; count = 0 }
            is Badge.Unplayed -> if (mark == null) { mark = "offen"; count = b.count.toInt() }
            is Badge.Seasons -> if (mark == null) { mark = "staffeln"; count = b.count.toInt() }
            else -> {}
        }
        val f = t.facts
        val episode = f.kind == "Episode"
        // An episode's details line is its code ("S2 · F2") and the year, on every row: the TV head and the long-press menu say which episode
        // it is. On the two personal rows the subtitle is that code; on the others it is the season, so the code comes from the numbers.
        val code = when {
            !episode -> null
            kind == RailKind.CONTINUE_WATCHING || kind == RailKind.NEXT_EPISODE -> t.subtitle
            else -> f.seasonNumber?.let { s -> f.episodeNumber?.let { e -> translated("S%lld · F%lld", s, e) } }
        }
        val details = listOfNotNull(code, f.year?.toString()).joinToString(" · ").ifEmpty { null }
        val address = t.image?.address
        val wide = t.image?.kind == ImageKind.BACKDROP
        return Tile(t.id, t.title, f.kind.orEmpty(), t.subtitle,
                    poster = if (wide) null else address, landscape = if (wide) address else null,
                    progress = t.progress?.toDouble(), mark = mark, markCount = count, detailsRow = details,
                    watched = t.badges.any { it is Badge.Watched }, episodeName = if (episode) f.name else null,
                    runtimeSeconds = f.runTimeTicks?.let { it / 10_000_000.0 },
                    positionSeconds = f.positionTicks?.takeIf { it > 0 }?.let { it / 10_000_000.0 },
                    continueWatchingRow = t.remaining, rowKey = t.rowKey, seriesId = f.seriesId)
    }

    /** The rows in the shape `railsRead` reads, for the cold-start preview (`StartPreview`). */
    fun previewJson(rails: List<Rail>): String = JSONObject().put("reihen", JSONArray(rails.map { r ->
        JSONObject().put("titelSchluessel", r.key ?: JSONObject.NULL).put("name", r.title).put("quer", r.landscape)
            .put("kennung", r.id).put("bibliothek", r.library).put("sprungArt", r.jumpArt).put("sprungSortierung", r.jumpSorting)
            .put("kacheln", JSONArray(r.tiles.map { k ->
                JSONObject().put("id", k.id).put("name", k.name).put("typ", k.type).put("unterzeile", k.subline)
                    .put("plakat", k.poster).put("quer", k.landscape).put("fortschritt", k.progress).put("marke", k.mark)
                    .put("markenzahl", k.markCount).put("angabenzeile", k.detailsRow).put("gesehen", k.watched)
                    .put("folgenname", k.episodeName).put("laufzeitSekunden", k.runtimeSeconds).put("positionSekunden", k.positionSeconds)
                    .put("weiterschauenzeile", k.continueWatchingRow).put("row_key", k.rowKey).put("serienId", k.seriesId)
            }))
    })).toString()

    /** `swiftly_library::SMALL_RAIL_ID`. */
    private const val SMALL_ROW = "mediathek"
}
