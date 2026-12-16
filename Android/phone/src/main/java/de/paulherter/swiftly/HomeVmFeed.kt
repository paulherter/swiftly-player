package de.paulherter.swiftly

import de.paulherter.swiftly.rustcore.AccountRef
import de.paulherter.swiftly.rustcore.Badge
import de.paulherter.swiftly.rustcore.HomeIntent
import de.paulherter.swiftly.rustcore.HomeLibraryChoice
import de.paulherter.swiftly.rustcore.HomePrefs
import de.paulherter.swiftly.rustcore.HomeVm
import de.paulherter.swiftly.rustcore.ImageKind
import de.paulherter.swiftly.rustcore.LoadFailKind
import de.paulherter.swiftly.rustcore.LoadState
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

/**
 * **The Home rows from the core's `HomeVm`, the model the iPhone reads** (`HomePageModel.loadRust` / `HomeModel` in SwiftlyCore).
 * The core decides what a row holds, among others the one small-library row ("Deine Mediathek") that takes the place of the
 * split "new" rows on a small server. The page keeps its own `Rail`/`Tile` shapes; this only moves the core's rails into them.
 */
internal object HomeVmFeed {
    class Answer(val rails: List<Rail>, val failure: String?) {
        /** The core could not reach the server (the old `gestoert`). */
        val disturbed: Boolean get() = failure != null
    }

    private var cached: Triple<AccountRef, HomePrefs, HomeVm>? = null

    /** One model per account and settings, as `RustHomeFeed.model(for:prefs:)` keeps it on iOS. Off the main thread. */
    @Synchronized
    private fun model(app: SwiftlyApplication): HomeVm? {
        val account = app.rk.account() ?: return null
        val e = app.settings
        val prefs = HomePrefs(e.newAccessDisconnected, e.genreChips, e.startGenres, !e.nextUpRewatching,
                              e.nextUpMaxDays.toLong(), e.continueAndNextUpOneRow)
        cached?.let { if (it.first == account && it.second == prefs) return it.third }
        return app.rk.core().homeVmWith(account, Texts.language, prefs).also { cached = Triple(account, prefs, it) }
    }

    /**
     * The core's facts line per title ("2015 · Drama", "2020 · 2 Staffeln · Krimi") for the TV header zone, one request for
     * every id (`HomeVm.tileDetailsMany`, tvOS `HomePageModel.enrichForHeader`). Empty when the server cannot be asked.
     */
    suspend fun factsLines(app: SwiftlyApplication, ids: List<String>): Map<String, String> = withContext(Dispatchers.IO) {
        if (ids.isEmpty()) return@withContext emptyMap()
        val vm = model(app) ?: return@withContext emptyMap()
        val answer = runCatching { vm.tileDetailsMany(ids) }
        answer.exceptionOrNull()?.let { AppLog.writeOut("[Start] Angaben nicht geladen: ${it.message}") }
        answer.getOrNull().orEmpty().filter { it.detailsLine.isNotBlank() }.associate { it.id to it.detailsLine }
            .also { AppLog.writeOut("[Start] Angaben fuer ${it.size} von ${ids.size} Titeln") }
    }

    /** Loads until the core's status settles (`HomeModel.loadSettled`): ready and not refreshing, offline or signed out. */
    suspend fun load(app: SwiftlyApplication): Answer = withContext(Dispatchers.IO) {
        val vm = model(app) ?: throw IllegalStateException("home")
        val e = app.settings
        vm.setStartLibraries(e.startLibraries.map { HomeLibraryChoice(it.id, it.name, it.collection) })
        vm.setRowOrder(startOrderEffective(app))
        vm.setLibrariesOff(app.rk.librariesOff())
        vm.setDownloaded(app.downloads.homeItems().toList())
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
        val failure = when (val l = vm.load().load) {
            is LoadState.Offline -> "offline"
            is LoadState.Failed -> when (l.kind) {
                LoadFailKind.SERVER -> "server"
                LoadFailKind.DENIED -> "abgelehnt"
                LoadFailKind.UNREADABLE -> "unlesbar"
            }
            else -> if (vm.status().status == CoreStatus.SIGNED_OUT) "abgelehnt" else null
        }
        Answer(rails(app, vm), failure)
    }

    private fun rails(app: SwiftlyApplication, vm: HomeVm): List<Rail> {
        val e = app.settings
        val hidden = e.startOut.toSet()
        return vm.rails().rails.mapNotNull { r ->
            // The small-library row stands where the first "new" row would (iOS `HomeView` draws it in that row's case).
            val id = if (r.id == SMALL_ROW) (if (e.newAccessDisconnected) "neueFilme" else "neuzugaenge") else r.id
            // The rows switched off (`startAus`); the anime row follows the new series row (the Mac's `fixedRails`).
            if ((if (id == "neueAnime") "neueSerien" else id) in hidden) return@mapNotNull null
            val tiles = vm.tiles(r.id, 0u, r.count).ifEmpty { r.tiles }
            railOf(r, id, tiles)
        }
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
        // On the two personal rows an episode's subtitle is its code ("S2 · E2"); the details line is that and the year.
        val code = if (episode && (kind == RailKind.CONTINUE_WATCHING || kind == RailKind.NEXT_EPISODE)) t.subtitle else null
        val details = listOfNotNull(code, f.year?.toString()).joinToString(" · ").ifEmpty { null }
        val address = t.image?.address
        val wide = t.image?.kind == ImageKind.BACKDROP
        return Tile(t.id, t.title, f.kind.orEmpty(), t.subtitle,
                    poster = if (wide) null else address, landscape = if (wide) address else null,
                    progress = t.progress?.toDouble(), mark = mark, markCount = count, detailsRow = details,
                    watched = t.badges.any { it is Badge.Watched }, episodeName = if (episode) f.name else null,
                    runtimeSeconds = f.runTimeTicks?.let { it / 10_000_000.0 },
                    positionSeconds = f.positionTicks?.takeIf { it > 0 }?.let { it / 10_000_000.0 },
                    continueWatchingRow = t.remaining, rowKey = t.rowKey)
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
                    .put("weiterschauenzeile", k.continueWatchingRow).put("row_key", k.rowKey)
            }))
    })).toString()

    /** `swiftly_library::SMALL_RAIL_ID`. */
    private const val SMALL_ROW = "mediathek"
}
