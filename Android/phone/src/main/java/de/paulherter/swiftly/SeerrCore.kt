package de.paulherter.swiftly

import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import de.paulherter.swiftly.rustcore.BadgeKind
import de.paulherter.swiftly.rustcore.LibraryFailure
import de.paulherter.swiftly.rustcore.ListLoad
import de.paulherter.swiftly.rustcore.legacyItemImage
import de.paulherter.swiftly.rustcore.serverAuthorization
import de.paulherter.swiftly.rustcore.OwnHeader
import de.paulherter.swiftly.rustcore.RowWork
import de.paulherter.swiftly.rustcore.SeerrBadge
import de.paulherter.swiftly.rustcore.SeerrConnection
import de.paulherter.swiftly.rustcore.SeerrDiscoverRails
import de.paulherter.swiftly.rustcore.SeerrHub
import de.paulherter.swiftly.rustcore.SeerrLibrary
import de.paulherter.swiftly.rustcore.SeerrListsScreen
import de.paulherter.swiftly.rustcore.ServerKind as MediaServerKind
import de.paulherter.swiftly.rustcore.SeerrRequestRow
import de.paulherter.swiftly.rustcore.SeerrRequestsInfo
import de.paulherter.swiftly.rustcore.SeerrSeasonRowInfo
import de.paulherter.swiftly.rustcore.SeerrSheetInfo
import de.paulherter.swiftly.rustcore.SeerrTileCard
import de.paulherter.swiftly.rustcore.SeerrArrival
import de.paulherter.swiftly.rustcore.SeerrTitleScreen
import de.paulherter.swiftly.rustcore.SeerrRequestResult
import de.paulherter.swiftly.shared.Glyph
import de.paulherter.swiftly.shared.Strength
import de.paulherter.swiftly.shared.Symbol
import de.paulherter.swiftly.shared.Texts
import de.paulherter.swiftly.design.SwiftlyTokens
import de.paulherter.swiftly.design.parts.swiftlySheetListFade
import de.paulherter.swiftly.design.parts.SwiftlyPartsTheme
import de.paulherter.swiftly.design.parts.SwiftlyStatusMode
import de.paulherter.swiftly.design.parts.posterLineIndent
import de.paulherter.swiftly.shared.Theme
import de.paulherter.swiftly.shared.translated
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.future.await
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject

/**
 * The shared core's Seerr screens over the connection in use (`SeerrModel.hub` on Apple): one hub per
 * access, the screens share it. Everything here is the core's: the words, the quota, the states. The host only
 * keeps the stored access and answers the two library questions ([AndroidSeerrLibrary]).
 * Call from a background thread: the first call builds the core.
 */
class SeerrScreens(private val app: SwiftlyApplication) {
    private var access: String? = null
    private var hubValue: SeerrHub? = null
    private var listsValue: SeerrListsScreen? = null
    val library = AndroidSeerrLibrary(app)

    @Synchronized private fun renew() {
        val now = app.seerrAccess()
        if (hubValue != null && now == access) return
        access = now
        // Before the hub exists: a Seerr address typed next to a Plex server may be the Engine of another account.
        app.rk.core().seerrNoteEngines(app.seerrEngines())
        val connection = now?.let { connectionOf(it) }
        val model = connection?.let { app.rk.core().seerrModel(it, null) }
        val hub = SeerrHub(model, Texts.language, library)
        hubValue = hub
        listsValue = SeerrListsScreen(hub)
    }

    /** For everything that asks Seerr: waits while the start still decides about the move to https ([SeerrStartGate]). */
    suspend fun ready(): SeerrScreens { app.seerrStart.await(); return this }

    fun hub(): SeerrHub { renew(); return hubValue!!.also(::tellMediaServer) }

    /** Which media server the account is on: the core offers "Vom Server löschen" by it. Told on every use of the hub, since a server stored as Jellyfin may be recognised as an Engine later. */
    private fun tellMediaServer(hub: SeerrHub) {
        val kind = when {
            app.seerrAtEngine() -> MediaServerKind.SWIFTLY
            app.kind() == ServerKind.Plex.raw -> MediaServerKind.PLEX
            app.kind() == "emby" -> MediaServerKind.EMBY
            else -> MediaServerKind.JELLYFIN
        }
        val address = app.rk.account()?.baseUrl ?: app.seerrServer()
        if (address.isNotEmpty()) hub.setMediaServer(address, kind)
    }
    fun lists(): SeerrListsScreen { renew(); return listsValue!! }
    fun title(art: String, tmdb: Long) = SeerrTitleScreen(hub(), art, tmdb)

    companion object {
        /** The stored access (`{"adresse","keks","koepfe":[{"name","wert"}]}`) as the core's connection. */
        fun connectionOf(access: String): SeerrConnection? = runCatching {
            val o = JSONObject(access)
            val heads = o.optJSONArray("koepfe") ?: JSONArray()
            SeerrConnection(o.getString("adresse"), o.optString("keks"),
                (0 until heads.length()).map { heads.getJSONObject(it).let { h -> OwnHeader(h.getString("name"), h.getString("wert")) } })
        }.getOrNull()

        /** The access to store for a connection the core handed back. */
        fun accessOf(c: SeerrConnection): String = JSONObject().put("adresse", c.address).put("keks", c.cookie)
            .apply { if (c.headers.isNotEmpty()) put("koepfe", JSONArray(c.headers.map { JSONObject().put("name", it.name).put("wert", it.value) })) }.toString()

        fun headersOf(json: String): List<OwnHeader> = runCatching {
            val a = JSONArray(json); (0 until a.length()).map { a.getJSONObject(it).let { h -> OwnHeader(h.getString("name"), h.getString("wert")) } }
        }.getOrDefault(emptyList())
    }
}

/** The Jellyfin side of the Seerr screens (`JellyfinSeerrLibrary` on Apple): which library item has a TMDB id; "scan again". */
class AndroidSeerrLibrary(private val app: SwiftlyApplication) : SeerrLibrary {
    private fun session(): JSONObject? = app.store.accounts?.let { KernRules.bundleActive(it) }?.let { runCatching { JSONObject(it) }.getOrNull() }

    private fun call(method: String, path: String): JSONObject? {
        val s = session() ?: return null
        val address = s.optString("serverURL").trimEnd('/') + path
        val signIn = serverAuthorization(s.optString("accessToken"), app.store.devicesIdentifier().lowercase(), android.os.Build.MODEL, SwiftlyApplication.BuildConfigVersion)
        val c = de.paulherter.swiftly.rustcore.host.RedirectWay.open(address, mapOf("Authorization" to signIn, "Accept" to "application/json"),
            method, own = ownHeadersFields(address)) { it.connectTimeout = 8000; it.readTimeout = 8000 }
        return try { if (c.responseCode in 200..299) (if (method == "GET") JSONObject(c.inputStream.bufferedReader().readText()) else JSONObject()) else null } finally { c.disconnect() }
    }

    override suspend fun find(art: String, tmdb: Long): String? = withContext(Dispatchers.IO) {
        if (app.kind() == ServerKind.Plex.raw) return@withContext null
        try {
            val kind = if (art == "tv") "Series" else "Movie"
            val items = call("GET", "/Items?Recursive=true&IncludeItemTypes=$kind&AnyProviderIdEquals=tmdb.$tmdb&Fields=ProviderIds&Limit=20")?.optJSONArray("Items")
                ?: return@withContext null
            (0 until items.length()).map { items.getJSONObject(it) }
                .firstOrNull { it.optJSONObject("ProviderIds")?.optString("Tmdb") == tmdb.toString() }?.optString("Id")?.takeIf { it.isNotEmpty() }
        } catch (e: CancellationException) { throw e } catch (_: Exception) { null }
    }

    /**
     * A collection or person of the Seerr search that the own library has (iOS `ownTarget(for:)`, `JellyfinClient.itemID(tmdb:kind:title:)`):
     * the item of that kind with the TMDB id; it opens the library's own page. The server's search by name comes first (a server
     * that ignores the provider filter answers with the whole library), every answer is checked against the TMDB id.
     * `null` on Plex or when the server has none.
     */
    private suspend fun ownItem(kind: String, tmdb: Long, title: String?): GridTile? = withContext(Dispatchers.IO) {
        if (app.kind() == ServerKind.Plex.raw) return@withContext null
        fun find(extra: String, limit: Int): JSONObject? {
            val items = call("GET", "/Items?Recursive=true&IncludeItemTypes=$kind&Fields=ProviderIds&EnableImages=false&Limit=$limit$extra")
                ?.optJSONArray("Items") ?: return null
            return (0 until items.length()).map { items.getJSONObject(it) }.firstOrNull { o ->
                o.optString("Type", kind) == kind &&
                    o.optJSONObject("ProviderIds")?.let { it.optString("Tmdb").ifEmpty { it.optString("tmdb") } } == tmdb.toString()
            }
        }
        try {
            val named = title?.takeIf { it.isNotBlank() }?.let { find("&searchTerm=" + java.net.URLEncoder.encode(it, "UTF-8"), 50) }
            val o = named ?: find("&AnyProviderIdEquals=tmdb.$tmdb", 200) ?: return@withContext null
            val id = o.optString("Id").takeIf { it.isNotEmpty() } ?: return@withContext null
            GridTile(id, o.optString("Name"), kind, null, cover(id), null, null, 0)
        } catch (e: CancellationException) { throw e } catch (_: Exception) { null }
    }

    suspend fun ownCollection(tmdb: Long, title: String? = null): GridTile? = ownItem("BoxSet", tmdb, title)

    /** A person of the Seerr search that the own library has; the tile carries the library's portrait. */
    suspend fun ownPerson(tmdb: Long, title: String?): GridTile? = ownItem("Person", tmdb, title)

    /** The library item's own cover; the "ist da" banner shows it before the TMDB poster. */
    override suspend fun cover(id: String): String? {
        if (app.kind() == ServerKind.Plex.raw) return null
        val json = app.store.accounts?.let { KernRules.bundleActive(it) } ?: return null
        return legacyItemImage(json, id, "", 360).takeIf { it.isNotEmpty() }
    }

    override suspend fun refresh() {
        withContext(Dispatchers.IO) {
            if (app.kind() == ServerKind.Plex.raw || runCatching { call("POST", "/Library/Refresh") }.getOrNull() == null)
                throw LibraryFailure.Other("The media server did not take the library scan")
        }
    }
}

val SeerrTileCard.key: String get() = "$art:$tmdb"

fun tmdbImage(path: String?, width: Int): String? =
    path?.takeIf { it.isNotBlank() }?.let { if (it.startsWith("http")) it else "https://image.tmdb.org/t/p/w$width$it" }

/** The colour and glyph of a status, one table for tiles, rows and pages (the core decides the words). */
object SeerrBadgeMark {
    // iOS `BadgeKind.tint` (SeerrBridge+Title.swift:13-20): warning where someone must act, accent for what is in progress,
    // the quiet tone for what can be asked for or is blocked; declined and failed keep the error tone.
    fun color(kind: BadgeKind): Color = when (kind) {
        BadgeKind.WAITS -> Theme.warning
        BadgeKind.AVAILABLE -> Theme.font
        BadgeKind.REQUESTABLE, BadgeKind.BLOCKED -> Theme.fontQuiet
        BadgeKind.DECLINED, BadgeKind.FAILED -> Theme.error
        BadgeKind.SEARCHING, BadgeKind.SOON, BadgeKind.FETCHING, BadgeKind.PARTIAL -> Theme.accent
    }

    fun glyph(kind: BadgeKind): Glyph = when (kind) {
        BadgeKind.REQUESTABLE -> Glyph.Plus
        BadgeKind.WAITS -> Glyph.Clock
        BadgeKind.SOON -> Glyph.Calendar
        BadgeKind.SEARCHING -> Glyph.Magnifier
        BadgeKind.FETCHING -> Glyph.LoadCircle
        BadgeKind.PARTIAL -> Glyph.Contrast
        BadgeKind.AVAILABLE -> Glyph.Checkmark
        BadgeKind.DECLINED -> Glyph.Cross
        // iOS: `exclamationmark.triangle` for a failed fetch (`seerr_title.rs`), `nosign` for blocked (no twin glyph: the circled cross).
        BadgeKind.FAILED -> Glyph.Warning
        BadgeKind.BLOCKED -> Glyph.CrossCircle
    }
}

/** Every title of a row once, in order: Seerr lists some twice (across its pages), and a key used twice crashes a lazy row (#91). */
internal fun List<SeerrTileCard>.eachOnce(): List<SeerrTileCard> = distinctBy { it.key }

/**
 * A poster tile of the core's list for a title the server does not have: the part's tile, faded, with the state at its top right
 * (iOS `SwiftlyTile(card:)`). Without a picture the face is the colour plate with the title on it (`PicturePlate`).
 */
@Composable
fun SeerrCardTile(k: SeerrTileCard, modifier: Modifier = Modifier, zoomRow: String? = null, perform: () -> Unit) {
    val art = translated(if (k.art == "tv") "Serie" else "Film")
    val badge = k.badge?.takeIf { !k.onServer }
    // With a `zoomRow` the page zooms out of this tile like out of any other (iOS `SeerrTitleLink` is a `swiftlyZoomSource`); the tap notes which tile it was.
    val pick = de.paulherter.swiftly.design.parts.swiftlyZoomPick()
    de.paulherter.swiftly.design.parts.SwiftlyTile(
        mode = de.paulherter.swiftly.design.parts.SwiftlyTileMode.Poster,
        size = de.paulherter.swiftly.design.parts.SwiftlyTileSize.Phone,
        title = k.title, modifier = modifier.reveal(), subtitle = listOfNotNull(k.year?.toString(), art).joinToString(" · "), fills = true,
        faded = !k.onServer, fadesIn = true, progress = badge?.progress?.toFloat(), look = rememberTileLook(),
        // The core's line already starts with the title ("Nordstern, Wird geholt · 62 %").
        accessibilityLabel = k.announcement.takeIf { it.isNotEmpty() },
        corner = badge?.let { b -> { SeerrBadgeCapsule(b) } },
        onClick = { zoomRow?.let { pick?.note(it, k.key) }; perform() },
        zoomRow = zoomRow, zoomId = k.key,
    ) {
        val address = tmdbImage(k.poster, 342)
        var missing by remember(address) { mutableStateOf(address == null) }
        if (missing) PicturePlate(k.title)
        // Over the plate, not instead of it: the picture comes when the server is back.
        if (address != null) ServerPicture(model = address, contentDescription = null, contentScale = ContentScale.Crop,
                        modifier = Modifier.fillMaxSize(), onMissing = { missing = true })
    }
}

/** The face of a tile without a picture: a colour surface with the title on it (up to two lines), the colour from the title (iOS `PicturePlate`). */
@Composable
fun PicturePlate(title: String) {
    // `Picture.swift` PicturePlate: two lines at most; the size steps 17, 15, 13, 12, 11 until the longest word fits a line.
    androidx.compose.foundation.layout.BoxWithConstraints(Modifier.fillMaxSize().background(Theme.profileBrush(title)), contentAlignment = Alignment.Center) {
        val pad = SwiftlyTokens.Spacing.sm.dp
        val measurer = androidx.compose.ui.text.rememberTextMeasurer()
        val base = Theme.categoryLarge
        val room = with(androidx.compose.ui.platform.LocalDensity.current) { (maxWidth - pad * 2).toPx() }
        val scale = remember(title, room, base) {
            val steps = listOf(17f, 15f, 13f, 12f, 11f).map { it / 17f }
            steps.firstOrNull { sc ->
                title.split(' ', '\n', '-').all { w -> measurer.measure(w, base.copy(fontSize = base.fontSize * sc)).size.width <= room }
            } ?: steps.last()
        }
        Text(title, style = base.copy(fontSize = base.fontSize * scale), color = Theme.font, textAlign = androidx.compose.ui.text.style.TextAlign.Center,
             maxLines = 2, overflow = TextOverflow.Ellipsis, modifier = Modifier.padding(pad))
    }
}

/**
 * The mark a Seerr badge becomes on a tile (iOS `SeerrBadgeCapsule`): the tile's badge plate with a dot in the state colour and the
 * core's short word (`wartet`, `62 %`, `28. Nov.`); without a word, or for "+", the state's symbol stands instead.
 */
@Composable
fun SeerrBadgeCapsule(b: SeerrBadge) {
    val hasWord = b.word.isNotEmpty() && b.word != "+"
    de.paulherter.swiftly.design.parts.SwiftlyTileBadgePlate(1f) {
        if (hasWord) {
            Box(Modifier.size((SwiftlyTokens.Spacing.xs + 2).dp).background(SeerrBadgeMark.color(b.kind), CircleShape))
            de.paulherter.swiftly.design.parts.SwiftlyTileBadgeWord(b.word, 1f)
        } else {
            Symbol(SeerrBadgeMark.glyph(b.kind), 13.dp, color = SeerrBadgeMark.color(b.kind), strength = Strength.Bold)
        }
    }
}

/** The status mark of a season row: the same capsule as on the tiles. */
@Composable
fun Capsule(b: SeerrBadge, modifier: Modifier = Modifier) { Box(modifier) { SeerrBadgeCapsule(b) } }

/** A tile on the server (or partly) opens the library's own page, any other the Seerr page. */
suspend fun openSeerrCard(app: SwiftlyApplication, card: SeerrTileCard, open: (Destination) -> Unit) {
    if (card.art == "movie" || card.art == "tv") {
        val partly = card.badge?.kind == BadgeKind.PARTIAL
        val id = if (card.onServer || partly) app.seerr.library.find(card.art, card.tmdb) else null
        if (id != null) { open(Destination(id, card.title, if (card.art == "tv") "Series" else "Movie")); return }
    }
    open(Destination(card.key, card.title, "Seerrtitel"))
}

/** A Seerr that does not answer, with one way out: the short state on the phone, the whole sentence wide (iOS `SearchView.offlineBox`).
 * Wide, it stops at the reading width less the page margins, which the search grid already keeps (iOS `offlineBox`: padding inside the frame).
 */
@Composable
fun SeerrOfflineBox(retry: () -> Unit) = Box(Modifier.fillMaxWidth()) { // a grid cell forces its width on its direct child
    // A quiet line and one calm button (iOS `SearchView.offlineBox`), no card.
    Column(Modifier.readColumn(LocalWide.current, -Theme.margin(true)).padding(bottom = SwiftlyTokens.Spacing.railTitle.dp),
           verticalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.md.dp)) {
        de.paulherter.swiftly.design.parts.SwiftlyNoticeLine(if (LocalWide.current) translated("Seerr antwortet gerade nicht. Deine Bibliothek läuft normal.") else translated("Seerr nicht erreichbar"),
            glyph = { Symbol(Glyph.WlanFrom, SwiftlyTokens.TypeScale.bodyDefault.size.dp, color = androidx.compose.material3.LocalContentColor.current) })
        de.paulherter.swiftly.design.parts.SwiftlyButton(translated("Erneut versuchen"),
            de.paulherter.swiftly.design.parts.SwiftlyButtonStyle(de.paulherter.swiftly.design.parts.SwiftlyButtonMode.Secondary), retry)
    }
}

/**
 * The library's own tile of a Seerr card (its search line, marks and picture as a normal title), or `null` when the server does not have it.
 * One lookup for the phone's discover rails and the TV's (tvOS `SeerrSearchFlow.resolve` / `ownTarget`): the id by TMDB number, then the
 * library search for the title finds the tile with its watched or open-count mark.
 */
suspend fun seerrOwnTile(app: SwiftlyApplication, card: SeerrTileCard): GridTile? = try {
    val id = app.seerr.library.find(card.art, card.tmdb)
    if (id == null) null else {
        val json = withContext(Dispatchers.IO) { app.rk.search(card.title).await() }
        val hits = JSONArray(json)
        (0 until hits.length()).map { gridTileRead(hits.getJSONObject(it)) }.firstOrNull { it.id == id }
    }
} catch (e: CancellationException) { throw e } catch (_: Exception) { null }

/**
 * The rails of the empty search page (trending, popular, upcoming): the core's order and titles. A title the own server has (or has
 * in part) is a normal poster tile of the library and opens its normal page; every other one is a Seerr tile (iOS `SeerrDiscoverView.tile`,
 * `SeerrSearchFlow.resolve`).
 */
@Composable
fun SeerrDiscoverBlock(app: SwiftlyApplication, rails: SeerrDiscoverRails?, open: (Destination) -> Unit) {
    val run = rememberCoroutineScope()
    // The library's tile of a Seerr card (by `SeerrTileCard.key`), looked up side by side; a card without one stays a Seerr tile.
    val own = remember { androidx.compose.runtime.mutableStateMapOf<String, GridTile>() }
    LaunchedEffect(rails) {
        val todo = rails?.rails.orEmpty().flatMap { it.tiles }.filter {
            (it.art == "movie" || it.art == "tv") && (it.onServer || it.badge?.kind == BadgeKind.PARTIAL) && it.key !in own
        }.distinctBy { it.key }.take(24)
        kotlinx.coroutines.coroutineScope {
            todo.forEach { card ->
                launch {
                    val tile = seerrOwnTile(app, card)
                    // The search line starts with the kind and ends with seasons or runtime; a library tile of a rail says the year (iOS `SwiftlyTile`).
                    if (tile != null) own[card.key] = tile.copy(subline = tile.subline?.split(" \u00b7 ")?.firstOrNull { p -> p.length == 4 && p.all(Char::isDigit) })
                }
            }
        }
    }
    // One column: the caller is a single grid item, and several roots in an item are drawn on top of each other.
    // iOS SeerrDiscoverView.swift:19-24: `Spacing.sm` above the first rail and `railsSpacing` between them (not above each, as
    // `Segment` does: the first rail stood 32 too low, runde9 cell 9); title to row `Spacing.md`.
    val wide = LocalWide.current
    val margin = Theme.margin(wide)
    val poster = Theme.railsWidth(wide)
    Column(Modifier.padding(top = SwiftlyTokens.Spacing.sm.dp), verticalArrangement = Arrangement.spacedBy(Theme.railsSpacing)) {
        rails?.rails?.filter { it.tiles.isNotEmpty() }?.forEach { rail ->
            Column(verticalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.md.dp)) {
                de.paulherter.swiftly.design.parts.SwiftlyRailHeader(rail.title, titleColor = Theme.font, linkColor = Theme.fontQuiet,
                    modifier = Modifier.padding(horizontal = margin))
                androidx.compose.foundation.lazy.LazyRow(flingBehavior = de.paulherter.swiftly.design.parts.rememberSwiftlyFling(), contentPadding = PaddingValues(horizontal = margin),
                    horizontalArrangement = Arrangement.spacedBy(Theme.tileSpacing)) {
                    tilesWithKey(rail.tiles, { it.key }) { t ->
                        val tile = own[t.key]
                        if (tile != null) GridTileView(tile, Modifier.width(poster)) { open(Destination(tile.id, tile.title, tile.type)) }
                        else SeerrCardTile(t, Modifier.width(poster), zoomRow = "discover-${rail.title}") { run.launch { openSeerrCard(app, t, open) } }
                    }
                }
            }
        }
    }
}

// ---------------------------------------------------------------- request sheet

/** Opens the request sheet of a title page or season chooser: the core's rows, quota line, choices and button. */
fun seerrSheetShow(app: SwiftlyApplication, screen: SeerrTitleScreen, season: Long?, afterwards: () -> Unit) {
    app.sheet.value = seerrSheetRequest(app, screen, screen.openSheet(season), afterwards)
}

/** The request sheet in the package's sheet card (iOS `RequestSheet`): title, rows, one text action and the cancel row. */
private fun seerrSheetRequest(app: SwiftlyApplication, screen: SeerrTitleScreen, first: SeerrSheetInfo, afterwards: () -> Unit): SheetRequest =
    SheetRequest(first.title, emptyList(), null, content = { close ->
        SeerrSheetContent(app, screen, first, close, afterwards)
    }) {}

/** The pick list of quality or folder: the same card, the options as list entries, the cancel row leads back to the request. */
private fun seerrChoiceRequest(app: SwiftlyApplication, screen: SeerrTitleScreen, title: String, options: List<Pair<String, String>>, selected: String,
                               choose: (String) -> SeerrSheetInfo, afterwards: () -> Unit): SheetRequest =
    SheetRequest(title, emptyList(), null, content = { _ ->
        val back = { app.sheet.value = seerrSheetRequest(app, screen, screen.info().sheet, afterwards) }
        val list = rememberScrollState()
        Column(Modifier.heightIn(max = de.paulherter.swiftly.design.parts.SwiftlyPartsTheme.sheetListMax.dp).swiftlySheetListFade(list).verticalScroll(list, flingBehavior = de.paulherter.swiftly.design.parts.rememberSwiftlyFling())) {
            options.forEach { (id, name) ->
                de.paulherter.swiftly.design.parts.SwiftlyRow(de.paulherter.swiftly.design.parts.SwiftlyRowMode.ListEntry, name, selected = id == selected,
                    size = de.paulherter.swiftly.design.parts.sheetRowSize(), look = de.paulherter.swiftly.design.parts.LocalSwiftlySheetLook.current.rowLook,
                    action = { app.sheet.value = seerrSheetRequest(app, screen, choose(id), afterwards) })
            }
        }
        de.paulherter.swiftly.design.parts.SwiftlySheetLine()
        de.paulherter.swiftly.design.parts.SwiftlySheetCancel(perform = back)
    }) {}

@Composable
private fun SeerrSheetContent(app: SwiftlyApplication, screen: SeerrTitleScreen, first: SeerrSheetInfo, close: () -> Unit, afterwards: () -> Unit) {
    var sheet by remember { mutableStateOf(first) }
    var sending by remember { mutableStateOf(false) }
    val run = rememberCoroutineScope()
    val rowPick = SwiftlyTokens.Size.rowPick.dp
    // The quota line and the admin's choices fill in a moment later (`load_sheet`); the sheet is already there.
    LaunchedEffect(Unit) { sheet = withContext(Dispatchers.IO) { try { screen.loadSheet() } catch (e: CancellationException) { throw e } catch (_: Exception) { screen.info().sheet } } }
    if (sheet.rows.isNotEmpty()) {
        val list = rememberScrollState()
        Column(Modifier.heightIn(max = de.paulherter.swiftly.design.parts.SwiftlyPartsTheme.sheetListMax.dp).swiftlySheetListFade(list).verticalScroll(list, flingBehavior = de.paulherter.swiftly.design.parts.rememberSwiftlyFling())) {
            sheet.rows.forEach { r -> SheetSeason(r) { sheet = screen.toggle(r.number) } }
        }
    }
    sheet.fourK?.let { f ->
        Row(Modifier.fillMaxWidth().heightIn(min = rowPick).padding(horizontal = Theme.edgeSpacing), verticalAlignment = Alignment.CenterVertically) {
            Text(f.label, style = Theme.body, color = Theme.font, modifier = Modifier.weight(1f))
            ToggleSwitch(f.on) { sheet = screen.setFourK(it) }
        }
    }
    sheet.quality?.let { q ->
        ChoiceLine(q.label, q.value, q.options.isNotEmpty()) {
            app.sheet.value = seerrChoiceRequest(app, screen, q.label, q.options.map { it.id to it.name }, q.selected, { id -> screen.chooseQuality(id.toLong()) }, afterwards)
        }
    }
    sheet.folder?.let { f ->
        ChoiceLine(f.label, f.value, f.options.isNotEmpty()) {
            app.sheet.value = seerrChoiceRequest(app, screen, f.label, f.options.map { it.id to it.name }, f.selected, { id -> screen.chooseFolder(id) }, afterwards)
        }
    }
    // The line's space is there only while it can still fill in (reading, or showing a line, or the refusal): it fades in inside it, so the
    // button below never moves. Without a limit nothing ever comes into it, and an empty reserve was a dead gap above the action.
    if (sheet.quotaLoading || sheet.quotaLine != null || sheet.error != null) {
        Column(Modifier.fillMaxWidth().padding(horizontal = Theme.edgeSpacing).padding(top = if (sheet.rows.isEmpty()) 0.dp else 12.dp, bottom = 12.dp),
               verticalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.xs.dp)) {
            Text(sheet.quotaLine ?: " ", style = Theme.small, color = if (sheet.quotaWarning) Theme.warning else Theme.fontQuiet,
                 modifier = Modifier.graphicsLayer { alpha = if (sheet.quotaLine == null) 0f else 1f })
            sheet.error?.let { Text(it, style = Theme.small, color = Theme.warning) }
        }
    }
    de.paulherter.swiftly.design.parts.SwiftlySheetLine()
    val enabled = sheet.primary.enabled && !sending
    Box(Modifier.fillMaxWidth().heightIn(min = rowPick).then(if (enabled) Modifier.pressRow {
        sending = true
        run.launch {
            val result = withContext(Dispatchers.IO) { try { screen.confirm() } catch (e: CancellationException) { throw e } catch (_: Exception) { SeerrRequestResult.NotSent } }
            sending = false
            when (result) {
                is SeerrRequestResult.Requested, is SeerrRequestResult.Exists -> { close(); afterwards() }
                else -> sheet = screen.info().sheet
            }
        }
    } else Modifier), contentAlignment = Alignment.Center) {
        Text(sheet.primary.text, style = Theme.body.copy(fontWeight = FontWeight.SemiBold), color = if (enabled) Theme.accent else Theme.fontVeryQuiet)
    }
    de.paulherter.swiftly.design.parts.SwiftlySheetLine()
    de.paulherter.swiftly.design.parts.SwiftlySheetCancel(perform = close)
}

@Composable
private fun SheetSeason(r: SeerrSeasonRowInfo, toggle: () -> Unit) {
    Row(Modifier.fillMaxWidth().heightIn(min = SwiftlyTokens.Size.rowPick.dp).then(if (r.selectable) Modifier.pressRow(toggle) else Modifier).padding(horizontal = Theme.edgeSpacing),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.sm.dp)) {
        Text(r.title, style = Theme.body, color = if (r.selectable) Theme.font else Theme.fontVeryQuiet)
        r.episodes?.let { Text("· $it", style = Theme.small, color = Theme.fontVeryQuiet) }
        Spacer(Modifier.weight(1f))
        // Round like the Downloads edit mode's pick circle; what is already there or on its way says so in the row's end.
        if (!r.selectable) Text(r.badge.word.ifEmpty { r.badge.line }, style = Theme.small, color = Theme.fontVeryQuiet)
        else Symbol(if (r.selected) Glyph.CheckmarkCircleFilled else Glyph.Ring, 20.dp, color = if (r.selected) Theme.accent else Theme.fontVeryQuiet)
    }
}

/**
 * The season chooser of a library series with Seerr (`SeasonPickerSheet` on Apple): one row per season the core knows. A season
 * the server has switches the page (its own name, a tick on the open one); every other one is grey with the core's state and,
 * when it can be asked for, a tap opens the request sheet for exactly that season.
 */
@Composable
fun ColumnScope.SeerrSeasonPicker(rows: List<SeerrSeasonRowInfo>, library: List<Season>, selected: String?,
                                  select: (String) -> Unit, request: (Long) -> Unit, cancel: () -> Unit = {}) {
    // `SeasonPickerHost`: the package's list-entry rows (check on the left, the chosen one bold), a hairline and the cancel row.
    val list = rememberScrollState()
    Column(Modifier.heightIn(max = de.paulherter.swiftly.design.parts.SwiftlyPartsTheme.sheetListMax.dp)
        .swiftlySheetListFade(list).verticalScroll(list, flingBehavior = de.paulherter.swiftly.design.parts.rememberSwiftlyFling())) {
        rows.forEach { r ->
            val own = if (r.onServer) library.firstOrNull { it.number?.toLong() == r.number } else null
            if (own != null) {
                de.paulherter.swiftly.design.parts.SwiftlyRow(de.paulherter.swiftly.design.parts.SwiftlyRowMode.ListEntry, own.name, // the page tab's name
                    selected = own.id == selected, size = de.paulherter.swiftly.design.parts.sheetRowSize(), look = de.paulherter.swiftly.design.parts.LocalSwiftlySheetLook.current.rowLook, action = { select(own.id) })
            } else {
                de.paulherter.swiftly.design.parts.SwiftlyRow(de.paulherter.swiftly.design.parts.SwiftlyRowMode.ListEntry, r.title,
                    dimmed = true, enabled = r.selectable, size = de.paulherter.swiftly.design.parts.sheetRowSize(), look = de.paulherter.swiftly.design.parts.LocalSwiftlySheetLook.current.rowLook,
                    action = { request(r.number) }, custom = { SeerrBadgeCapsule(r.badge) })
            }
        }
    }
    de.paulherter.swiftly.design.parts.SwiftlySheetLine()
    de.paulherter.swiftly.design.parts.SwiftlySheetCancel(perform = cancel)
}

/** A choice row of the admin's sheet ("Qualität", "Ordner"): the value and a chevron; it opens the options. */
@Composable
private fun ChoiceLine(label: String, value: String, open: Boolean, perform: () -> Unit) {
    // A reserved row (the choices are still being read, no options yet) stands but does not open an empty list.
    Row(Modifier.fillMaxWidth().heightIn(min = SwiftlyTokens.Size.rowPick.dp).then(if (open) Modifier.pressRow(perform) else Modifier)
            .padding(horizontal = Theme.edgeSpacing), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.sm.dp)) {
        Text(label, style = Theme.body, color = Theme.font, modifier = Modifier.weight(1f))
        Text(value, style = Theme.small, color = Theme.fontQuiet, maxLines = 1)
        Symbol(Glyph.AngleRight, 11.dp, color = Theme.fontVeryQuiet, strength = Strength.Semibold)
    }
}

// ---------------------------------------------------------------- home block

internal const val dismissedKey = "seerrArrivalDismissed"
private const val hintKey = "seerrArrivalHint"
/** Like [seerrRequestsOn] and [dismissedRead] it reads `StartOrderStore.version`: an open page asks again when another device changed it (F-417). */
fun seerrArrivalOn(app: SwiftlyApplication): Boolean { StartOrderStore.version.intValue; return app.store.rememberValue(hintKey) != "0" }
/** The "Meine Anfragen" rail on Home: off until switched on (core key `seerrRequestsRail`). */
fun seerrRequestsOn(app: SwiftlyApplication): Boolean { StartOrderStore.version.intValue; return app.store.rememberValue("seerrRequestsRail") == "1" }
/** The two Start switches write the setting and tell the Start page (`StartOrderStore.version`), which reloads the Seerr block with them. */
fun seerrArrivalSet(app: SwiftlyApplication, on: Boolean) { app.store.remember(hintKey, if (on) "1" else "0"); StartOrderStore.version.intValue++ }
fun seerrRequestsSet(app: SwiftlyApplication, on: Boolean) { app.store.remember("seerrRequestsRail", if (on) "1" else "0"); StartOrderStore.version.intValue++ }
/** The closed arrival cards: the synced list of ids as text (`["71","72"]`), or the ids with commas that versions up to 1.2.0-beta.8 wrote. */
internal fun dismissedRead(app: SwiftlyApplication): List<Long> {
    StartOrderStore.version.intValue
    return dismissedId.findAll(app.store.rememberValue(dismissedKey).orEmpty()).mapNotNull { it.value.toLongOrNull() }.toList()
}
private val dismissedId = Regex("\\d+")
internal fun dismissedWrite(app: SwiftlyApplication, ids: List<Long>) = app.store.remember(dismissedKey, org.json.JSONArray(ids.map { "$it" }).toString())

/** "Abspielen" on an arrival: a film plays; a series plays its next episode up (its page only when there is none). */
fun arrivalPlay(app: SwiftlyApplication, a: SeerrArrival, open: (Destination) -> Unit) {
    if (a.art != "tv") { playDefault(app, a.libraryId, null); return }
    // A series plays its next episode up, as on Apple: the core's series state names it (`stand`: the episode to resume
    // or the next one, and where to continue). Only a series without any playable episode opens its page.
    app.rk.series(a.libraryId).whenComplete { json, error ->
        val state = if (error == null) runCatching { seriesRead(json).state }.getOrNull() else null
        android.os.Handler(android.os.Looper.getMainLooper()).post {
            if (state != null) playDefault(app, state.id, state.since)
            else open(Destination(a.libraryId, a.title, "Series"))
        }
    }
}

// ---------------------------------------------------------------- my requests

/** The requests as a page of their own (kept for a deep link): the hub's content under the page's header. */
@Composable
fun SeerrRequestsPage(app: SwiftlyApplication, open: (Destination) -> Unit, back: () -> Unit) {
    SettingPage(translated("Meine Anfragen"), back) { SeerrRequestsContent(app, open) }
}

/** The user's requests with the core's state words, filter pills and withdraw: the "Anfragen" section of the hub. */
@Composable
fun ColumnScope.SeerrRequestsContent(app: SwiftlyApplication, open: (Destination) -> Unit, /** Inside another page: nothing stands there while it loads. */ embedded: Boolean = false) {
    var info by remember { mutableStateOf<SeerrRequestsInfo?>(null) }
    val run = rememberCoroutineScope()
    LaunchedEffect(RequestsChanged.version.intValue) {
        // The list of the last visit is there at once (the core's stash); the live read below replaces it.
        val stored = try { withContext(Dispatchers.IO) { app.seerr.lists().restoreRequests() } } catch (e: CancellationException) { throw e } catch (_: Exception) { null }
        if (stored != null && info == null) info = stored
        val live = withContext(Dispatchers.IO) { try { app.seerr.ready().lists().loadRequests() } catch (e: CancellationException) { throw e } catch (_: Exception) { null } }
        info = live ?: info
    }
    val i = info
    when {
        i == null || i.load == ListLoad.IDLE || (i.load == ListLoad.LOADING && i.rows.isEmpty()) ->
            if (!embedded) AppStatus(SwiftlyStatusMode.Loading, Glyph.Clock, translated("Wird geladen"))
        i.load == ListLoad.OFFLINE || i.load == ListLoad.FAILED ->
            SeerrOffline(i.error) { run.launch { info = withContext(Dispatchers.IO) { try { app.seerr.ready().lists().loadRequests() } catch (e: CancellationException) { throw e } catch (_: Exception) { null } } ?: info } }
        i.load == ListLoad.EMPTY -> AppStatus(SwiftlyStatusMode.Empty, Glyph.Tray, translated("Noch nichts angefragt"),
            translated("Was du bei Seerr anfragst, steht hier mit seinem Stand."))
        else -> ReadColumn(Alignment.Start) {
            AppChipRow {
                // A pill without a request says nothing; the chosen one stays.
                i.pills.filter { it.count > 0 || it.selected }.forEach { p -> AppChip(p.title + " " + p.count, selected = p.selected) { info = app.seerr.lists().selectPill(p.pill) } }
            }
            i.quotaSummary?.let { Text(it, style = Theme.small, color = Theme.fontQuiet, modifier = Modifier.padding(horizontal = Theme.margin(LocalWide.current)).padding(bottom = SwiftlyTokens.Spacing.xs.dp)) }

            i.rows.forEach { r -> RequestRow(r, open = { open(Destination(r.id.toString(), r.title, "Anfrage")) },
                withdraw = {
                    withdrawing(i, r.id, translated("Wird zurückgezogen…"))?.let { shown -> info = shown; run.launch { info = withContext(Dispatchers.IO) { app.seerr.lists().withdraw(r.id) } } }
                }) }
        }
    }
}

@Composable
private fun RequestRow(r: SeerrRequestRow, open: () -> Unit, withdraw: () -> Unit) {
    Column(Modifier.fillMaxWidth().padding(horizontal = Theme.margin(LocalWide.current), vertical = SwiftlyTokens.Spacing.sm.dp), verticalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.xs.dp)) {
        // The poster and the words open the request; "Zurückziehen" is a sibling of that tap (`RequestEntry`).
        RequestPosterRow(r.title, r.poster, requestMeta(r.art, r.detail), r.badge, Modifier.pressRow(open))
        if (r.work == RowWork.WORKING) Text(r.workText.orEmpty(), style = Theme.small.copy(fontWeight = FontWeight.Medium), color = Theme.accent,
                                            modifier = Modifier.padding(start = SwiftlyPartsTheme.posterLineIndent.dp))
        else if (r.canWithdraw) Box(Modifier.padding(start = SwiftlyPartsTheme.posterLineIndent.dp)) {
            AppChip(translated("Zurückziehen"), glyph = Glyph.Undo, perform = withdraw)
        }
    }
}
