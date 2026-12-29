package de.paulherter.swiftly

import de.paulherter.swiftly.shared.Glyph
import androidx.compose.material3.LocalContentColor
import de.paulherter.swiftly.shared.Symbol
import de.paulherter.swiftly.shared.Strength
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.text.appendInlineContent
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.text
import androidx.compose.ui.semantics.disabled
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import de.paulherter.swiftly.shared.Theme
import de.paulherter.swiftly.design.SwiftlyCrossfade
import de.paulherter.swiftly.design.SwiftlyMotion
import de.paulherter.swiftly.design.SwiftlyPending
import de.paulherter.swiftly.design.SwiftlyTokens
import de.paulherter.swiftly.design.parts.rememberSwiftlyFling
import de.paulherter.swiftly.design.parts.rememberSwiftlyRubberBand
import de.paulherter.swiftly.design.parts.swiftlyRecedesForPlayer
import de.paulherter.swiftly.design.smoothRoundedShape
import de.paulherter.swiftly.shared.translated
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.async
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.future.await
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import de.paulherter.swiftly.rustcore.SeerrSeasonRowInfo
import de.paulherter.swiftly.rustcore.SeerrTileCard
import de.paulherter.swiftly.rustcore.SeerrTitleScreen
import org.json.JSONArray
import org.json.JSONObject

data class Season(val id: String, /** The server's own name; pages show [name]. */ val serverName: String, val number: Int? = null) {
    /** "Staffel 6" for every numbered season, on every page: a server also passes TMDB's titles ("Only Murders in London"), which read
     *  as another show. Specials and seasons without a number keep the server's name (the core's `season_name`). */
    val name: String get() = number?.takeIf { it > 0 }?.let { translated("Staffel %d", it) } ?: seasonLabel(serverName)
}

/**
 * A season's name as the page shows it: the server's name read through the core's catalogue, as iOS hands it to its tab and list as a
 * localised key (a server's "Staffel 2" reads "Season 2" in English, through the numbered key); a name the catalogue does not know
 * stays as the server wrote it.
 */
internal fun seasonLabel(name: String): String =
    Regex("Staffel (\\d+)").matchEntire(name)?.let { translated("Staffel %d", it.groupValues[1].toInt()) } ?: translated(name)
data class EpisodesState(val id: String, val resume: Boolean, val remainingTime: String?, val progress: Double?,
                       val season: Int?, val episode: Int?, val since: Double? = null,
                       /** The player top bar facts of this episode (the core's `kopf`). */
                       val head: String? = null)
data class Episode(val id: String, val title: String, val subline: String?, val image: String?,
                 val progress: Double?, val watched: Boolean, val since: Double? = null,
                 /** Raw, for TV; `TvSeries` builds the catalog format "F2 · Title" from it. */
                 val name: String = "", val number: Int? = null,
                 val runtimeMin: Int? = null, val remainingTime: String? = null,
                 /** The player top bar facts of this episode (the core's `kopf`). */
                 val head: String? = null,
                 /** The server lists the episode without a file ("Fehlende Folgen zeigen"): dimmed, never played. */
                 val missing: Boolean = false,
                 /** The description (two lines in the row) and the community rating, both worded by the core. */
                 val overview: String? = null, val rating: String? = null,
                 /** The BlurHash of the still (the core's `bildUnschaerfe`): its stand-in until it has loaded. */
                 val blur: String? = null)

/** Reply from `Kern.series`; button text, season preselection and cast are already fixed there. */
data class Series(
    val id: String, val name: String, val year: String?, val seasonCount: Int?,
    val genres: String?, val headerImage: String?, val rating: Double?, val sharing: String?,
    val description: String?, val remembered: Boolean, val watched: Boolean,
    val planPresent: Boolean, val lossless: Boolean, val method: String?,
    val state: EpisodesState?, val buttonText: String, val seasons: List<Season>, val selected: String?,
    val actors: List<WithAct>,
    /** TV only, see `Tile.backdrop`. */
    val backdrop: String? = null,
    /** Title logo if the server has one, see `TitleMark`. */
    val logo: String? = null,
    /** The core's page seed (stored copies): seasons and state may still be missing. */
    val seed: Boolean = false,
    /** The picture the list tile showed, the hero's placeholder (see `Hero`). */
    val tileImage: String? = null,
    /** The series' TMDB id (from the server's provider ids): what the Seerr screens ask for. */
    val tmdb: Long? = null,
    /** The core's stored proof line of the episode the page offers (`beleg`, seed only): the chip shows from frame 1. */
    val proofStored: Boolean = false,
    /** The season button shows its chevron: the core's rule (`SeasonsPart.chevron`), always. */
    val seasonChevron: Boolean = true,
    /** The series' public page (TMDB, else IMDb) for the share button, from the core (`teilenLink`). */
    val shareLink: String? = null,
    /** The BlurHash of the head picture (the core's `kopfbildUnschaerfe`): its stand-in, and the page's colour, in frame 1. */
    val headerBlur: String? = null,
    /** The core's list for the player, with seasons that hold no episode (`staffelnPlayer`): the iPhone's player offers them too. */
    val allSeasons: List<Season> = emptyList(),
    /** The server gave no season list this time (`staffelnFehlen`). */
    val seasonsMissing: Boolean = false,
) {
    /** What the player's season button offers; the page itself shows [seasons]. */
    val playerSeasons: List<Season> get() = allSeasons.ifEmpty { seasons }

    /** The proof chip has an answer to show: the fresh plan's, or the stored one of an earlier visit. */
    val proofShown: Boolean get() = planPresent || proofStored

    /** Year · seasons · genres. One season is counted like any other number ("1 Staffel"), the core's rule (`staffelzahl`). */
    val secondaryLine: String
        get() = listOfNotNull(year, seasonCount?.let { translated("%lld Staffeln", it) }, genres).joinToString(" · ")
}

/** Frame 1 of a series page (see `titleSeed`): the head, the seasons and the viewer's state the core stored. */
internal fun seriesSeed(app: SwiftlyApplication, id: String): Series? =
    app.rk.seriesSeed(id).takeIf { it.isNotEmpty() }?.let { runCatching { seriesRead(it) }.getOrNull() }

/** The stored episode rows of one season, empty when the page never saw it. */
internal fun episodesSeed(app: SwiftlyApplication, series: String, season: String): List<Episode> =
    app.rk.episodesSeed(series, season).takeIf { it.isNotEmpty() }?.let { runCatching { episodesRead(it) }.getOrNull() }.orEmpty()

internal fun seriesRead(json: String): Series = JSONObject(json).let { o ->
    Series(o.getString("id"), o.getString("name"), o.fieldText("jahr"),
          if (o.isNull("staffelzahl")) null else o.getInt("staffelzahl"),
          o.fieldText("gattungen"), o.fieldText("kopfbild"), o.fieldNumber("bewertung"), o.fieldText("freigabe"),
          o.fieldText("beschreibung"), o.optBoolean("gemerkt"), o.optBoolean("gesehen"),
          o.optBoolean("planDa"), o.optBoolean("lossless") || o.optJSONObject("beleg")?.optBoolean("lossless") == true,
          o.fieldText("methode") ?: o.optJSONObject("beleg")?.fieldText("methode"),
          o.optJSONObject("stand")?.let { s ->
              EpisodesState(s.getString("id"), s.optBoolean("fortsetzen"), s.fieldText("restzeit"), s.fieldNumber("fortschritt"),
                          if (s.isNull("staffel")) null else s.getInt("staffel"), if (s.isNull("folge")) null else s.getInt("folge"), s.fieldNumber("ab"), s.optJSONObject("kopf")?.toString())
          },
          o.optString("knopftext"),
          o.fieldList("staffeln", ::seasonRead),
          o.fieldText("gewaehlt"),
          o.fieldList("darsteller") { WithAct(it.getString("id"), it.getString("name"), it.fieldText("rolle"), it.fieldText("bild"), it.optString("row_key").ifEmpty { it.getString("id") }) },
          if (o.has("kulisse")) o.fieldText("kulisse") else null, o.fieldText("logo"),
          o.optBoolean("vorab"), o.fieldText("kachelbild"), if (o.has("tmdb") && !o.isNull("tmdb")) o.getLong("tmdb") else null,
          o.has("beleg"), o.optBoolean("staffelpfeil", true), o.fieldText("teilenLink"),
          o.fieldText("kopfbildUnschaerfe"), if (o.has("staffelnPlayer")) o.fieldList("staffelnPlayer", ::seasonRead) else emptyList(),
          o.optBoolean("staffelnFehlen"))
}

private fun seasonRead(o: JSONObject) =
    Season(o.getString("id"), o.getString("name"), if (o.isNull("nummer") || !o.has("nummer")) null else o.getInt("nummer"))

/**
 * **A season list that did not come takes nothing away.** The core answers a series also when the server refused its seasons (429,
 * a time-out); the list is then empty, and the season button vanished from the player's Folgen and from the page. What [known] shows stays.
 */
internal fun Series.keepingSeasons(known: Series?): Series =
    if ((seasons.isNotEmpty() && !seasonsMissing) || known == null || known.id != id || known.seasons.isEmpty()) this
    else copy(seasons = known.seasons, allSeasons = known.allSeasons, seasonCount = known.seasonCount ?: seasonCount, selected = selected ?: known.selected)

/** The series for the player's Folgen, kept for the page too; without a season list the known or the stored one stands in. */
internal suspend fun seriesForPlayer(app: SwiftlyApplication, id: String): Series {
    val read = seriesRead(withContext(Dispatchers.IO) { app.rk.series(id).await() })
    val known = if (read.seasons.isEmpty() || read.seasonsMissing) app.seriesCache[id]?.takeIf { it.seasons.isNotEmpty() } ?: seriesSeed(app, id) else null
    return read.keepingSeasons(known).also { app.seriesCache[id] = it }
}

/** How long the open Folgen wait before they ask again for a season list that did not come. */
internal val seasonsAskedAgain = listOf(2_000L, 5_000L, 10_000L)

/** Each episode once: the TV strip keys its cells by the id, and a key used twice closes the app (#62). */
internal fun episodesRead(json: String): List<Episode> = JSONArray(json).let { a ->
    (0 until a.length()).map { i ->
        a.getJSONObject(i).let { f ->
            Episode(f.getString("id"), f.getString("titel"), f.fieldText("unterzeile"), f.fieldText("bild"), f.fieldNumber("fortschritt"), f.optBoolean("gesehen"), f.fieldNumber("ab"),
                  f.optString("name"), if (f.isNull("nummer")) null else f.getInt("nummer"),
                  if (f.isNull("laufzeitMin")) null else f.getInt("laufzeitMin"), f.fieldText("restzeit"), f.optJSONObject("kopf")?.toString(),
                  f.optBoolean("fehlt"), f.fieldText("beschreibung"), f.fieldText("bewertung"), f.fieldText("bildUnschaerfe"))
        }
    }.distinctBy { it.id }
}

/**
 * Mirrors iOS `SeriesDetailView` (narrow variant) and `SeasonTarget`: when an episode comes in,
 * the facade looks up its series and preselects its season.
 * **The core of the page is the single button**: Jellyfin's NextUp answers "episode in progress"
 * and "next unwatched" in one go. From the cache the page appears immediately.
 */
@Composable
fun SeriesPage(app: SwiftlyApplication, target: Destination, open: (Destination) -> Unit, back: () -> Unit) =
    // As on the film page: nothing inside the page animates in.
    de.paulherter.swiftly.design.SwiftlyArrivesStill { SeriesPageBody(app, target, open, back) }

@Composable
private fun SeriesPageBody(app: SwiftlyApplication, target: Destination, open: (Destination) -> Unit, back: () -> Unit) {
    var series by remember(target.id) { mutableStateOf(app.seriesCache[target.id] ?: seriesSeed(app, target.id)) }
    var season by remember(target.id) { mutableStateOf(series?.selected) }
    var episodes by remember(target.id) { mutableStateOf(season?.let { app.episodesCache[it] ?: episodesSeed(app, series?.id ?: target.id, it) }.orEmpty()) }
    /** Chosen by hand; a reload no longer corrects the season. */
    var selfSelected by remember(target.id) { mutableStateOf(false) }
    var similar by remember(target.id) { mutableStateOf<List<GridTile>?>(null) }
    var similarDisturbed by remember(target.id) { mutableStateOf(false) }
    // Why each part did not answer, in the core's word ([failureWord]).
    var similarCause by remember(target.id) { mutableStateOf<String?>(null) }
    var episodesCause by remember(target.id) { mutableStateOf<String?>(null) }
    var seriesCause by remember(target.id) { mutableStateOf<String?>(null) }
    var watchers by remember(target.id) { mutableStateOf<List<Watcher>>(emptyList()) }
    var extras by remember(target.id) { mutableStateOf<List<Extra>>(emptyList()) }
    // Without remembered episodes the placeholders show from the first frame, not only after the fetch.
    var episodesLoads by remember(target.id) { mutableStateOf(episodes.isEmpty()) }
    var episodesDisturbed by remember(target.id) { mutableStateOf(false) }
    var remembered by remember(target.id) { mutableStateOf(series?.remembered ?: false) }
    var watched by remember(target.id) { mutableStateOf(series?.watched ?: false) }
    var tab by rememberSaveable(target.id) { mutableIntStateOf(0) }
    var message by remember { mutableStateOf<String?>(null) }
    /** The schedule arrives after the page; until then the badge row keeps its place. */
    var planLoaded by remember(target.id) { mutableStateOf(series?.planPresent == true) }
    /** The series itself did not arrive: it used to show "Loading…" forever without "Try again". */
    var seriesDisturbed by remember(target.id) { mutableStateOf(false) }
    /** The last load reached no server: a stored page still stands, but its episode may not play. */
    var away by remember(target.id) { mutableStateOf(false) }
    val section = rememberCoroutineScope()
    val context = LocalContext.current
    val jerk = rememberJerk()
    val presses = remember(target.id) { PressedMarks() }

    suspend fun episodesLoad(seriesIdentifier: String, seasonIdentifier: String) {
        val begun = presses.loadBegins()
        episodesLoads = true
        try {
            val new = episodesRead(withContext(Dispatchers.IO) { app.rk.episodes(seriesIdentifier, seasonIdentifier).await() })
            app.episodesCache[seasonIdentifier] = new // the answer as it came: after a press that was taken the season is asked again
            if (season == seasonIdentifier) episodes = presses.over(new, begun)
            episodesDisturbed = false
            episodesCause = null
        } catch (e: CancellationException) { throw e } catch (e: Exception) {
            if (season == seasonIdentifier) { episodesCause = failureWord(e); episodesDisturbed = true }
        } finally { episodesLoads = false }
    }

    suspend fun planLoad(episodeIdentifier: String) {
        try {
            val o = JSONObject(withContext(Dispatchers.IO) { app.rk.plan(episodeIdentifier).await() })
            val new = series?.copy(planPresent = o.has("methode"), lossless = o.optBoolean("lossless"), method = o.fieldText("methode"))
            if (new != null) { series = new; app.seriesCache[target.id] = new }
            planLoaded = true
        } catch (e: CancellationException) { throw e } catch (_: Exception) { planLoaded = true }
    }

    // How many loads are on their way, also behind a page that stands.
    var running by remember(target.id) { mutableIntStateOf(0) }
    /** **One load for everything**, also after "Mark season watched"; a separate refresh once forgot the schedule on iOS. */
    suspend fun load() {
        val begun = presses.loadBegins()
        section.launch { watchers = watchersLoad(app, target.id) }
        running++
        try {
            // Similar titles arrive in the same step as the series (iOS `SeriesDetailView.load`); loading
            // them only after series and episodes made the bottom shift.
            val (hasRead, surroundings) = coroutineScope {
                val a = async(Dispatchers.IO) { app.rk.series(target.id).await() }
                val b = async(Dispatchers.IO) {
                    try { TitleField.read(JSONObject(app.rk.titleField(target.id).await())) }
                    catch (e: CancellationException) { throw e } catch (e: Exception) { TitleField.failed(e) }
                }
                seriesRead(a.await()) to b.await()
            }
            // Keep the already known schedule until the new one arrives, or the badge row flickers.
            val alt = series
            val read = if (alt != null && alt.state?.id == hasRead.state?.id)
                hasRead.keepingSeasons(alt).copy(planPresent = alt.planPresent, lossless = alt.lossless, method = alt.method, proofStored = alt.proofStored) else hasRead.keepingSeasons(alt)
            val choice = if (!selfSelected || season == null) read.selected else season
            // **One fade-in, not two.** If no episode is there yet, series and episodes arrive in the same
            // frame; before, the series showed first with placeholders and the list then shrank to the
            // episodes. If the prefetch fails, `episodesLoad` loads afterwards as before.
            val preOff = if (episodes.isEmpty() && choice != null && app.episodesCache[choice] == null) try {
                episodesRead(withContext(Dispatchers.IO) { app.rk.episodes(read.id, choice).await() })
            } catch (e: CancellationException) { throw e } catch (_: Exception) { null } else null
            // Only now: a press may have come while the episodes were on their way.
            val new = presses.over(read, begun)
            series = new
            app.seriesCache[target.id] = new
            // Fetch the schedule only now: `planLoad` writes into `series`. Started earlier, `series` was still
            // empty on first open (the episode fetch runs before), the result was lost and the badge missing.
            new.state?.let { st -> section.launch { planLoad(st.id) } } ?: run { planLoaded = true }
            similarDisturbed = surroundings.similar == null
            similarCause = surroundings.cause
            surroundings.similar?.let { similar = it }
            surroundings.extras?.let { extras = it; if (it.isEmpty() && tab == 3) tab = 0 }
            remembered = new.remembered
            watched = new.watched
            if (!selfSelected || season == null) season = choice
            if (preOff != null && choice != null && season == choice) {
                app.episodesCache[choice] = preOff
                episodes = presses.over(preOff, begun)
                episodesDisturbed = false
                episodesCause = null
                episodesLoads = false
            } else season?.let { s -> if (episodes.isEmpty()) app.episodesCache[s]?.let { episodes = it }; episodesLoad(new.id, s) }
            seriesDisturbed = false
            seriesCause = null
            away = false
        } catch (e: CancellationException) { throw e } catch (e: Exception) { away = true; seriesCause = failureWord(e); similarCause = null /* older than this answer */; seriesDisturbed = series == null || series?.seed == true }
        finally { running-- }
    }

    /** Switch first, then ask; if the server says no, revert and report. Then reload: the button shows a different episode. */
    fun episodeToggle(f: Episode) {
        val an = !f.watched
        jerk(Jerk.Lightweight)
        episodes = episodes.map { if (it.id == f.id) it.marked(an) else it }
        val press = presses.pressed(PageMark.Watched, an, f.id)
        section.launch {
            val reason = withContext(Dispatchers.IO) { app.rk.watched(f.id, an).await() }
            if (reason.isNotEmpty()) {
                val now = presses.refused(press)
                message = errorString(reason)
                // Back to the episode as it was, with its bar; a newer press on it stays.
                episodes = episodes.map { if (it.id != f.id) it else if (now == f.watched) f else it.marked(now) }
            } else { presses.saved(press); load() }
        }
    }

    // Reload after watching: the button now shows a different episode.
    val playsNow = app.play.value != null
    var hasPlay by remember { mutableStateOf(false) }
    LaunchedEffect(playsNow) { if (playsNow) hasPlay = true else if (hasPlay) { hasPlay = false; load() } }
    // And again once the end report is through; only then does the server know the position.
    // Also after a watch-state change (tile menu), like `pagesRefresh` on iOS.
    val ended = app.playbackEnded.intValue + app.watchStateChanged.intValue
    val endedInitial = remember { ended }
    LaunchedEffect(ended) { if (ended != endedInitial) load() }

    LaunchedEffect(target.id) { load() }
    // Also the switches that decide which seasons and episodes there are ("Fehlende Folgen zeigen", F-426); the page stands until the answer is there.
    LaunchedEffect(target.id) { followListsStale(app, { running > 0 }) { load() } }
    // All parts, not only the one that says so (F-433).
    AsksWhenServerSilent(app, partsSilent(seriesCause, episodesCause, similarCause)) { load() }

    val scroll = rememberScrollState()
    val density = LocalDensity.current.density
    val s = series
    // The Seerr side (`SeerrTitleFlow` on Apple): the core's season rows for the chooser (the server's seasons normal, the rest
    // grey and requestable) and the similar titles that are not on the server.
    val seerrOn = app.seerrConnected.value
    val libraryNumbers = s?.seasons.orEmpty().mapNotNull { it.number?.toLong() }
    var seerrScreen by remember(target.id) { mutableStateOf<SeerrTitleScreen?>(null) }
    var picker by remember(target.id) { mutableStateOf<List<SeerrSeasonRowInfo>>(emptyList()) }
    var seerrSimilar by remember(target.id) { mutableStateOf<List<SeerrTileCard>>(emptyList()) }
    LaunchedEffect(s?.tmdb, libraryNumbers, seerrOn) {
        val tmdb = s?.tmdb
        if (!seerrOn || tmdb == null) { seerrScreen = null; picker = emptyList(); seerrSimilar = emptyList(); return@LaunchedEffect }
        val screen = seerrScreen ?: withContext(Dispatchers.IO) { app.seerr.ready().title("tv", tmdb) }
        seerrScreen = screen
        withContext(Dispatchers.IO) {
            screen.setLibrarySeasons(libraryNumbers)
            try { screen.load() } catch (e: CancellationException) { throw e } catch (_: Exception) {}
        }
        picker = screen.seasonPicker()
        seerrSimilar = try { withContext(Dispatchers.IO) { app.seerr.ready().lists().similar("tv", tmdb) } } catch (e: CancellationException) { throw e } catch (_: Exception) { emptyList() }
    }
    val name = s?.name ?: target.name
    val marked = watchlistMark(s != null, s?.seed == true, away, remembered)

    fun toggle(mark: PageMark, an: Boolean, setDown: (Boolean) -> Unit, question: suspend (String, Boolean) -> String) {
        val id = s?.id ?: return
        jerk(Jerk.Lightweight)
        // The series carries it too: the schedule arrives later and stores the series again (`planLoad`).
        fun show(on: Boolean) { setDown(on); series = series?.marked(mark, on) }
        show(an)
        val press = presses.pressed(mark, an)
        section.launch {
            val reason = withContext(Dispatchers.IO) { question(id, an) }
            if (reason.isNotEmpty()) {
                val now = presses.refused(press)
                show(now); message = errorString(reason)
                // A load that came in meanwhile stored the press.
                app.seriesCache[target.id]?.let { app.seriesCache[target.id] = it.marked(mark, now) }
            } else { show(presses.saved(press)); app.seriesCache.remove(target.id) }
        }
    }

    fun trailerStart() {
        section.launch { trailerStart(app, context, target.id)?.let { message = it } }
    }

    // **The header image's colour under the page**, as on the film page (`MoodReason`).
    val mood = rememberImageAudio(s?.headerImage, s?.headerBlur)
    // At the top the page gives way under the finger, and the picture and the page's colour grow with it.
    val band = rememberSwiftlyRubberBand()
    val heroTop = de.paulherter.swiftly.design.parts.rememberHeroTop(scroll, band)
    // The mesh of the page's colour is wider than the page: without the clip it covered the tablet's sidebar.
    Box(Modifier.fillMaxSize().clipToBounds().background(Theme.reason)) {
        // The page is the header's haze source (`HeaderAndContent`): the detail header blurs what runs under it.
        HeaderAndContent(header = { DetailHeader(name, { detailStrength(scroll.value.toFloat(), density) }, back, right = shareRight(name, s?.shareLink)) }) { _ ->
        CompositionLocalProvider(LocalImageColor provides true, LocalImageAudio provides mood.tones) {
        Column(Modifier.fillMaxSize().verticalScroll(scroll, band, flingBehavior = rememberSwiftlyFling())
            .moodReason(mood, Theme.heroHeightValue, heroTop)) {
            Box(Modifier.fillMaxWidth()) {
            // Only the content steps back under the player; the picture and the page's colour stay (iOS `RecedesForPlayer`).
            Hero(s?.headerImage, name, "", mood, tile = s?.tileImage, top = heroTop, blur = s?.headerBlur, part = HeroPart.Picture)
            Column(Modifier.fillMaxWidth().swiftlyRecedesForPlayer()) {
            Hero(null, name, s?.secondaryLine.orEmpty(), logo = if (app.settings.titleAsLogo) s?.logo else null, part = HeroPart.Title)

            // iOS `SeriesPageFrame`: `Spacing.xs` on top, `blockGap` between the blocks, `actionGap` between button and row (the
            // film page's values; pruefer runde5 s05 measured the head 20 pt short with 14/8).
            val wide = LocalWide.current
            Column(Modifier.padding(horizontal = Theme.edgeSpacing).padding(top = 4.dp).titleColumn(wide),
                   verticalArrangement = Arrangement.spacedBy(Theme.blockGap)) {
                ProofRow(s != null, s?.proofShown == true, s?.lossless == true, s?.method, s?.rating, s?.sharing, planPending = s != null && !planLoaded)

                // Without the server the button plays the file on this device (F-328, the core's `SeriesVm.up_next`).
                val entries = app.downloads.entries.value
                val here = remember(entries, away, s, target.id) { episodeOnDevice(entries, target.id, s?.state?.id, away, s != null && !s.seed) }
                // Always exactly one button. While the next episode is looked for it is gray and empty (`SeriesView.primaryButton`).
                // Button and action row form one block: `actionGap` between them, `blockGap` to everything else.
                Column(Modifier.padding(bottom = 8.dp).titleActionBlock(wide), verticalArrangement = Arrangement.spacedBy(Theme.actionGap)) {
                Column(verticalArrangement = Arrangement.spacedBy(9.dp)) {
                    PlayButton(Glyph.Play, here?.second ?: s?.buttonText ?: translated("Lädt…"),
                               an = here != null || s?.state != null, main = true, blank = here == null && (s == null || (s.seed && s.state == null)),
                               progress = s?.state?.progress.takeIf { here == null }, remaining = s?.state?.remainingTime.takeIf { here == null },
                               // Long press: the versions of the episode the button starts (iPhone `PlayMenu`). Only the state
                               // episode's versions are asked, per press; with one version nothing opens and the hold is swallowed.
                               lengthy = {
                                   val st = s?.state
                                   if (st != null && here == null) section.launch {
                                       val episode = withContext(Dispatchers.IO) { runCatching { titleRead(app.rk.title(st.id).await()) }.getOrNull() }
                                       versionMenu(app, episode, st.id, st.since)?.invoke()
                                   }
                               }) {
                        val st = s?.state
                        if (here != null) { jerk(Jerk.Medium); app.play.value = PlayRequest(here.first.id, here.first.resumeFrom) }
                        else if (st != null) { jerk(Jerk.Medium); playDefault(app, st.id, st.since, st.head) }
                    }
                }

                // The package's action row (`titleActionRow` on iOS): Merken, Gesehen, Laden, Mehr. Download sits in the row, always
                // via the load selection, also for a season: single episodes must always be selectable. The trailer is never in the row
                // (iOS `SeriesView.moreActions`): the Mehr menu lists it.
                val seerrWords by produceState(SeerrMenuWords(), app.seerrAccess(), app.settings.coreSwitchesTaken()) { seerrMenuFollow(app) { value = it } }
                TitleActionRow(listOfNotNull(
                    if (app.settings.watchlist) actionField(if (marked == true) Glyph.BookmarkFilled else Glyph.Bookmark, translated("Merkliste"),
                        translated(if (marked == true) "Gemerkt (Aktionszeile)" else "Merken (Aktionszeile)"), marked == true) { // caption keys of TitleActionRow.swift:35
                        watchlistPress(marked)?.let { want -> toggle(PageMark.Watchlist, want, { remembered = it }) { id, an -> app.rk.remember(id, an).await() } }
                    } else null,
                    actionField(if (watched) Glyph.CheckmarkCircleFilled else Glyph.CheckmarkCircle, translated("Gesehen"), translated("Gesehen"), watched) {
                        toggle(PageMark.Watched, !watched, { watched = it }) { id, an -> app.rk.watched(id, an).await() }
                    },
                    if (app.settings.downloadButtonShow) actionField(Glyph.TrayArrowDown, translated("Laden"), translated("Laden"), false) { // the film page's tray (iOS `DownloadGlyph` without entries)
                        s?.let { loadSelectionShow(app, it.id, it.name, it.seasons) }
                    } else null,
                    actionField(Glyph.More, translated("Mehr"), translated("Mehr"), false) {
                        // The core's list (`DetailVm::more_menu`): the trailer (when Download has the row's place), "Abspielen auf ...",
                        // "Folge von vorn", "Gemeinsam schauen" or "Nächste Folge" (the core rule), shuffle, metadata.
                        val more = phoneMore(app, series = true, planKnown = s?.state != null, begun = false,
                            together = app.gemeinsam.value.mayCreate)
                        // Translated: German "F" for Folge, English "E" for episode. This was hard-coded as "E",
                        // also in German.
                        val abbreviation = s?.state?.let { st -> if (st.season != null && st.episode != null) " · " + translated("S%d F%d", st.season, st.episode) else "" }.orEmpty()
                        app.sheet.value = SheetRequest(name + abbreviation, more.choices + listOfNotNull(seerrWords.report?.let { Choice(MORE_REPORT, it) }, seerrWords.delete?.let { Choice(MORE_DELETE, it) }), null,
                                more.icons + (MORE_REPORT to Glyph.ReportBubble) + (MORE_DELETE to Glyph.Papierkorb),
                                cautionary = setOf(MORE_DELETE)) { choice ->
                            if (s?.state?.let { st -> app.playOnChosen(choice, st.id) } == true) return@SheetRequest
                            if (choice == MORE_DELETE) {
                                s?.id?.let { id -> section.launch { kotlinx.coroutines.delay(SheetSwitch)
                                    if (!deleteFlowOpen(app, id, back)) message = translated("Seerr kennt diesen Titel nicht.") } }
                                return@SheetRequest
                            }
                            if (choice == MORE_REPORT) {
                                s?.id?.let { id -> section.launch { kotlinx.coroutines.delay(SheetSwitch)
                                    if (!reportIssueOpen(app, id, null)) message = translated("Dieser Titel hat keine TMDB-Nummer.") } }
                                return@SheetRequest
                            }
                            if (choice == "gemeinsam") {
                                s?.state?.let { st -> section.launch { kotlinx.coroutines.delay(SheetSwitch)
                                    sharedCreateOpen(app, st.id, if (st.season != null && st.episode != null) sharedTitleRow("", s.name, st.season, st.episode) else s.name) } }
                                return@SheetRequest
                            }
                            section.launch {
                                when (choice) {
                                    "trailer" -> trailerStart()
                                    "vonvorn" -> s?.state?.let { st -> playDefault(app, st.id, null, st.head) }
                                    // Without a next episode, report it rather than silently doing nothing.
                                    "naechste" -> s?.state?.let { st ->
                                        val afterThat = withContext(Dispatchers.IO) { app.rk.episodeAfter(st.id, s.id).await() }
                                        if (afterThat.isNotEmpty()) playDefault(app, afterThat, null)
                                        else message = translated("Danach kommt nichts mehr.")
                                    }
                                    // Mixes all episodes once (`ShuffleRun` in the package); "Next episode" in the player follows it.
                                    "zufaellig" -> {
                                        val first = withContext(Dispatchers.IO) { app.rk.shuffleStart(s?.id ?: return@withContext "").await() }
                                        if (first.isNotEmpty()) playDefault(app, first, 0.0)
                                        else message = translated("Die Folge konnte nicht geladen werden.")
                                    }
                                    "metadaten" -> {
                                        val id = s?.id ?: return@launch
                                        val reason = withContext(Dispatchers.IO) { app.rk.metadataRefresh(id).await() }
                                        message = if (reason.isEmpty()) translated("Der Server liest die Metadaten neu ein.") else errorString(reason)
                                    }
                                }
                            }
                        }
                    },
                ))
                }
                if (s?.description == null && (s == null || s.seed)) DescriptionSlot()
                s?.description?.let { CollapsibleText(it) }
            }

            Spacer(Modifier.height(SwiftlyTokens.Spacing.xl.dp))
            // The season choice lives in the first tab (selected season name + chevron); tapping the selected
            // first tab opens the "Staffel wählen" sheet (iPhone `PageTab(firstLabel:onReselect:)`).
            val seasons = s?.seasons.orEmpty()
            fun pick(new: String) {
                selfSelected = true
                if (new != season) {
                    season = new
                    episodes = app.episodesCache[new].orEmpty()
                    s?.id?.let { id -> section.launch { episodesLoad(id, new) } }
                }
            }
            fun seasonSheet() {
                // The button is always a menu (the core's chevron rule); only without any season there is nothing to list yet.
                if (seasons.isEmpty() && picker.isEmpty()) return
                val screen = seerrScreen
                if (picker.isEmpty() || screen == null) {
                    app.sheet.value = SheetRequest(translated("Staffel wählen"), seasons.map { Choice(it.id, it.name) }, season) { new -> pick(new) }
                    return
                }
                // The core's rows: seasons the server has switch the page, the others ask for a request (grey, with their state).
                app.sheet.value = SheetRequest(translated("Staffel wählen"), emptyList(), null, content = { close ->
                    SeerrSeasonPicker(picker, seasons, season, select = { close(); pick(it) }, cancel = close, request = { number ->
                        close()
                        seerrSheetShow(app, screen, number) {
                            section.launch {
                                withContext(Dispatchers.IO) { try { screen.refresh() } catch (e: CancellationException) { throw e } catch (_: Exception) {} }
                                picker = screen.seasonPicker()
                            }
                        }
                    })
                }) {}
            }
            PageTab(listOfNotNull(translated("Folgen"), translated("Besetzung"), translated("Ähnliches"), if (extras.isNotEmpty()) translated("Extras") else null), tab,
                firstLabel = if (seasons.isEmpty()) null else (seasons.firstOrNull { it.id == season }?.name ?: translated("Staffel")),
                firstChevron = s?.seasonChevron ?: true, chevronOpen = app.sheet.value?.title == translated("Staffel wählen"),
                onReselect = { seasonSheet() }) { tab = it }

            SwiftlyCrossfade(tab, label = "reiter", role = SwiftlyMotion.Role.Section) { r ->
                when (r) {
                    0 -> Column {
                        // No lines between episodes: the image carries the row, 12 above and below.
                        // While loading four rows stand in the final shape, never "No episodes" (iOS `SeriesView.episodesList`).
                        if (seriesDisturbed && episodes.isEmpty()) DisturbHint(app.serverAddress(), seriesCause, retry = { seriesDisturbed = false; section.launch { load() } })
                        else if (episodesDisturbed) DisturbHint(app.serverAddress(), episodesCause, retry = { s?.id?.let { id -> season?.let { st -> section.launch { episodesLoad(id, st) } } } })
                        else if (episodes.isEmpty()) {
                            if (s == null || s.seed || (s.seasons.isNotEmpty() && episodesLoads)) repeat(4) { EpisodesPlaceholder() }
                            else EmptyHint(translated(if (s.seasons.isEmpty()) "Keine Folgen" else "Keine Folgen in dieser Staffel"))
                        }
                        // A downloaded episode always plays, also when the server is away and the list never came.
                        if ((seriesDisturbed && episodes.isEmpty()) || episodesDisturbed) {
                            val all = app.downloads.entries.value
                            val number = seasons.firstOrNull { it.id == season }?.number
                            val here = remember(all, target.id, number) { inPlayOrder(episodesHere(all, target.id, number)) }
                            Column(Modifier.readColumn(wide, Theme.margin(wide))) {
                                here.forEach { p ->
                                    key(p.id) {
                                        val row = Episode(p.id, listOfNotNull(p.episode?.let { "$it." }, p.title).joinToString(" "),
                                            p.runtimeTicks?.takeIf { it >= 600_000_000L }?.let { translated("%lld Min.", (it / 600_000_000L).toInt()) },
                                            app.downloads.imageFile(p.id).takeIf { it.exists() }?.let { "file://" + it.absolutePath },
                                            progress = null, watched = p.watched)
                                        EpisodesRow(row, loaded = true) { app.play.value = PlayRequest(p.id, p.resumeFrom) }
                                    }
                                }
                            }
                        }
                        val noNetwork = !app.downloads.network.value
                        // Only which ones are on the device, so a running download's progress does not redraw the list.
                        val onDevice by remember { derivedStateOf { app.downloads.entries.value.filter { it.state == "fertig" }.mapTo(HashSet()) { it.id } } }
                        val episodeRow: @Composable (Episode) -> Unit = { f ->
                            // Swipe toggles watched; `SwipeRow` with tick or back arrow.
                            key(f.id) {
                                val loaded = f.id in onDevice
                                if (!playsOffline(noNetwork, if (loaded) "fertig" else null)) {
                                    // No swipe, no menu, no tap: nothing opens into an error.
                                    EpisodesRow(f, offline = true) { }
                                } else if (f.missing) {
                                    // No swipe, no menu, no tap: the server has no file for it.
                                    EpisodesRow(f, loaded = loaded) { }
                                } else
                                SwipeRow(if (f.watched) Glyph.Undo else Glyph.Checkmark,
                                           translated(if (f.watched) "Ungesehen" else "Gesehen"), perform = { episodeToggle(f) }) {
                                    // **Long press: the tile menu**, as on every other episode (`TileMenu`): play,
                                    // watched/unwatched, download, watch together.
                                    val menu = tilePressMenu(TileMenuRequest(f.id, f.title, "Episode", f.image, landscape = true, f.subline, resumeSeconds = f.since,
                                                                             afterwards = { section.launch { load() } }))
                                    EpisodesRow(f, menu = menu, loaded = loaded) { playDefault(app, f.id, f.since, f.head) }
                                }
                            }
                        }
                        Column(Modifier.readColumn(wide, Theme.margin(wide))) {
                            // Only over rows that are there: the line has no place over an empty or unread season.
                            if (noNetwork && episodes.isNotEmpty()) OfflineEpisodesLine()
                            if (wide) {
                                // Two columns, 32 apart (each row carries the margin on both sides, the pair takes it back).
                                episodes.chunked(2).forEach { pair ->
                                    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(de.paulherter.swiftly.design.SwiftlyTokens.Spacing.cardGap.dp - Theme.margin(true) * 2),
                                        verticalAlignment = Alignment.Top) {
                                        Box(Modifier.weight(1f)) { episodeRow(pair[0]) }
                                        Box(Modifier.weight(1f)) { if (pair.size > 1) episodeRow(pair[1]) }
                                    }
                                }
                            } else episodes.forEach { f -> episodeRow(f) }
                        }
                    }
                    1 -> {
                        val folks = s?.actors.orEmpty()
                        if (folks.isEmpty() && (s == null || s.seed)) Grid(List(4) { it }, columns = { width -> maxOf(1, ((width + 14f) / (84f + 14f)).toInt()) }, spacing = 14) { PersonPlaceholder() }
                        else if (folks.isEmpty()) EmptyHint(translated("Keine Besetzung hinterlegt."))
                        else Grid(folks, columns = { width -> maxOf(1, ((width + 14f) / (84f + 14f)).toInt()) }, spacing = 14) { p ->
                            Box(Modifier.fillMaxWidth(), contentAlignment = Alignment.TopCenter) {
                                CastTile(p) { open(Destination(p.id, p.name, "Person", p.role, name)) }
                            }
                        }
                    }
                    3 -> LazyRow(Modifier.padding(top = SwiftlyTokens.Spacing.page.dp), flingBehavior = de.paulherter.swiftly.design.parts.rememberSwiftlyFling(),
                                 contentPadding = PaddingValues(horizontal = Theme.edgeSpacing), horizontalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.md.dp)) {
                        items(extras, key = { it.rowKey }) { x -> ExtraTile(x) { jerk(Jerk.Medium); app.play.value = PlayRequest(x.id, null) } }
                    }
                    else -> {
                        val list = similar
                        if (similarDisturbed && list.isNullOrEmpty() && seerrSimilar.isEmpty()) DisturbHint(app.serverAddress(), similarCause, retry = { similarDisturbed = false; section.launch { load() } })
                        else if (list == null && seerrSimilar.isEmpty()) TileRowPlaceholder(wide)
                        else if (list != null && list.isEmpty() && seerrSimilar.isEmpty()) EmptyHint(translated("Nichts Ähnliches gefunden."))
                        else Grid(list.orEmpty() + seerrSimilar, columns = { Theme.columns(it, wide) }, spacing = 12) { k ->
                            when (k) {
                                is GridTile -> GridTileView(k) { open(Destination(k.id, k.title, k.type)) }
                                is SeerrTileCard -> SeerrCardTile(k) { section.launch { openSeerrCard(app, k, open) } }
                                else -> {}
                            }
                        }
                    }
                }
            }
            // After the tab content: a viewers row between the buttons and the tabs pushed the episode rows down when it arrived.
            Box(Modifier.padding(top = SwiftlyTokens.Spacing.sm.dp)) { WatchedBy(watchers) }
            Spacer(Modifier.navigationBarsPadding().height(SwiftlyTokens.Spacing.headerTop.dp))
            }
            }
        }
        }
        }
        HintStrip(message, Modifier) { message = null }
    }
}

/** `PageTab` of `Style.swift`: the package's page tabs, inset by the page margin so the hairline starts where the text does. */
@Composable
internal fun PageTab(title: List<String>, selected: Int, firstLabel: String? = null, firstChevron: Boolean = false, chevronOpen: Boolean = false,
                    onReselect: () -> Unit = {}, select: (Int) -> Unit) {
    de.paulherter.swiftly.design.parts.SwiftlyPageTabs(
        items = title.mapIndexed { i, t -> if (i == 0 && firstLabel != null) firstLabel else t },
        selected = selected, onSelect = select, modifier = Modifier.padding(horizontal = Theme.edgeSpacing),
        chevron = { Symbol(Glyph.AngleDown, 11.dp, color = LocalContentColor.current, strength = Strength.Semibold) },
        chevronShown = firstChevron, chevronOpen = chevronOpen, firstHint = translated("Staffel wählen"), onReselect = { onReselect() },
    )
    // Nothing between the tabs and the content: iOS puts the episode rows (and each tab's own top padding) right under
    // `PageTab` (SeriesView.swift:159-186); the 10 dp here put the first episode 10 dp lower than on the iPhone (runde9 cell 5).
}

/** Without network only an episode whose download is finished plays (iOS `SeriesView.episodeRow`). */
internal fun playsOffline(noNetwork: Boolean, downloadState: String?): Boolean = !noNetwork || downloadState == "fertig"

/**
 * The downloaded episode the main button takes and its words, or `null` for the server's own ([known]). With no server in reach ([away])
 * the known episode counts only when its file is here and not yet watched, else the first unwatched finished one stands in for it; the
 * same one when the server answered ([answered]) and named none. The choice and the words are the core's (`DownloadRules::next_episode`).
 */
internal fun episodeOnDevice(entries: List<DownloadItem>, series: String, known: String?, away: Boolean, answered: Boolean): Pair<DownloadItem, String>? {
    if (!away && (known != null || !answered)) return null
    val held = episodesHere(entries, series, null).ifEmpty { return null }
    val same = held.firstOrNull { it.id == known && !it.watched }
    val next = JSONObject(KernRules.downloadNextEpisode(DownloadItem.list(same?.let { listOf(it) } ?: held)))
    return held.firstOrNull { it.id == next.fieldText("id") }?.let { it to next.optString("knopftext") }
}

/**
 * The finished episodes of a series on this device: what the page lists under the hint while the server does not answer.
 * With [season] only that season, plus the episodes whose season is not known.
 */
internal fun episodesHere(entries: List<DownloadItem>, series: String, season: Int?): List<DownloadItem> =
    entries.filter { it.state == "fertig" && it.seriesIdentifier == series && (season == null || it.season == null || it.season == season) }

/** Above the episodes while there is no network (iOS `SeriesView.episodeRows`). */
@Composable
internal fun OfflineEpisodesLine() {
    Text(translated("Du bist offline. Abspielen geht nur mit geladenen Folgen."), style = Theme.caption, color = Theme.fontQuiet,
         modifier = Modifier.fillMaxWidth().padding(horizontal = Theme.edgeSpacing)
             .padding(bottom = de.paulherter.swiftly.design.SwiftlyTokens.Spacing.sm.dp))
}

/**
 * Mirrors `EpisodesRow`: image 148 × 83 (`episodeWidth` x `episodeHeight`), title "3. Name" on two lines, remaining or total time below.
 * **Watched steps back** instead of disappearing: image and title dimmed, tick on the image.
 * Bar and tick together would be the same information twice.
 * [offline]: it cannot play right now, so it recedes further than a missing one and takes no touch; a drag on it still scrolls the page.
 */
@Composable
internal fun EpisodesRow(f: Episode, end: (@Composable () -> Unit)? = null, menu: de.paulherter.swiftly.design.parts.SwiftlyPressMenu? = null, ongoing: Boolean = false, offline: Boolean = false,
                         /** The episode is on this device: the filled arrow at the picture's bottom right. */
                         loaded: Boolean = false, perform: () -> Unit) {
    val recede by animateFloatAsState(if (f.missing) 0.55f else 1f, tween(200), label = "fehlt")
    val rowModifier = if (offline) Modifier.alpha(0.45f * recede).semantics(mergeDescendants = true) { stateDescription = translated("Du bist offline."); disabled() }
    else (if (menu != null) Modifier.pressRowMenu(menu, perform) else Modifier.pressRow(perform)).let {
        if (f.missing) Modifier.alpha(recede).semantics(mergeDescendants = true) { stateDescription = translated("Nicht auf dem Server"); disabled() } else it.alpha(recede)
    }
    EpisodesRowsLayout(rowModifier, f.title, f.subline, if (f.watched) Theme.fontQuiet else Theme.font, end = end,
        rating = f.rating, overview = f.overview) {
        // A watched picture keeps its full colour: the check alone says it (iOS `WatchedCheckmark`).
        // The running episode in the player: a larger picture, no surface (`EpisodesRow.ongoing`).
        val width = if (ongoing) Theme.episodeWidthOngoing else Theme.episodeWidth
        Box(Modifier.size(width, width * (Theme.episodeHeight.value / Theme.episodeWidth.value)).clip(smoothRoundedShape(Theme.cornerTile)).background(Theme.area)) {
            rememberBlurPicture(f.blur)?.let { de.paulherter.swiftly.design.parts.SwiftlyBlurFill(it, Modifier.fillMaxSize()) }
            FadingPicture(f.image, modifier = Modifier.fillMaxSize())
            // Bar and tick together would be the same information twice.
            if (!f.watched) f.progress?.takeIf { it > 0 }?.let { ProgressBar(it, Modifier.align(Alignment.BottomStart)) }
            if (f.watched) WatchedCheckmark()
            // As the row's state, not a description: TalkBack reads "geladen" after the title (iOS `EpisodesRow.accessibilityValue`).
            if (loaded) Symbol(Glyph.LoadCircleFilled, 16.dp, Modifier.align(Alignment.BottomEnd).padding(6.dp)
                .semantics { stateDescription = translated("geladen") }, color = SwiftlyTokens.Colors.baseWhite.color)
        }
    }
}

/** Mirrors `EpisodesPlaceholder`: a row in its final shape, the words invisible under quiet bars. */
@Composable
private fun EpisodesPlaceholder() = Box(Modifier.clearAndSetSemantics {}) {
    EpisodesRowsLayout(Modifier, "10. Folgentitel", "45 min", Theme.font, placeholder = true) {
        LoadField(Modifier.size(Theme.episodeWidth, Theme.episodeHeight))
    }
}

/** A person of the cast tab while it loads: circle 76 and a bar for the name. */
@Composable
private fun PersonPlaceholder() = Column(Modifier.width(SwiftlyPending.personTile.dp), horizontalAlignment = Alignment.CenterHorizontally,
                                         verticalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.sm.dp)) {
    LoadField(Modifier.size(SwiftlyPending.skeletonPerson.dp), (SwiftlyPending.skeletonPerson / 2).dp)
    LoadField(Modifier.size(SwiftlyPending.skeletonPersonName.dp, de.paulherter.swiftly.design.parts.SwiftlyPartsTheme.skeletonTitleBar.dp), SwiftlyPending.skeletonTextCorner.dp)
}

/** One row of the similar titles' grid while it loads (iOS `GridPlaceholder(rails: 1)`). */
@Composable
private fun TileRowPlaceholder(wide: Boolean) = BoxWithConstraints(Modifier.fillMaxWidth().padding(horizontal = Theme.edgeSpacing).padding(top = SwiftlyTokens.Spacing.page.dp)) {
    val count = Theme.columns(maxWidth.value, wide)
    Row(horizontalArrangement = Arrangement.spacedBy(Theme.tileSpacing)) { repeat(count) { Box(Modifier.weight(1f)) { TilePlaceholder() } } }
}

/** Mirrors iOS `EpisodesRowsLayout`, the layout of an episode row; on iOS the season view's placeholder shares it. */
@Composable
internal fun EpisodesRowsLayout(modifier: Modifier, title: String, subline: String?, titleColor: Color,
                               end: (@Composable () -> Unit)? = null, rating: String? = null, overview: String? = null,
                               placeholder: Boolean = false, image: @Composable () -> Unit) {
    Row(Modifier.fillMaxWidth().then(modifier).padding(horizontal = Theme.edgeSpacing, vertical = 14.dp),
        horizontalArrangement = Arrangement.spacedBy(12.dp)) {
        image()
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.xs.dp)) {
            if (placeholder) {
                BarText(title, Theme.listTitle)
                subline?.let { BarText(it, Theme.footnote) }
            } else {
                // Row with image: title 15 semibold, subline 12.
                // Two lines like `.lineLimit(2)` on iOS; the image beside it is taller than two lines, so rows keep their height.
                Text(title, style = Theme.listTitle, color = titleColor, maxLines = 2, overflow = TextOverflow.Ellipsis)
                // The rating follows the time on the same caption line.
                // Two lines with an ellipsis: at a large font scale one line clipped the rating mid-glyph. TalkBack reads
                // "Bewertung 8,1" instead of the star symbol.
                listOfNotNull(subline, rating).takeIf { it.isNotEmpty() }
                    ?.let {
                        val spoken = listOfNotNull(subline, rating?.let { translated("Bewertung %@", it) }).joinToString(", ")
                        val line = androidx.compose.ui.text.buildAnnotatedString {
                            subline?.let { append(it); if (rating != null) append("  ") }
                            rating?.let { appendInlineContent("star", "★"); append(" $it") }
                        }
                        Text(line, inlineContent = RatingStar, style = Theme.footnote.copy(fontFeatureSettings = "tnum"), color = Theme.fontVeryQuiet, maxLines = 2,
                             overflow = TextOverflow.Ellipsis,
                             // As text, not contentDescription: in the merged row a description would hide the title.
                             modifier = Modifier.clearAndSetSemantics { text = androidx.compose.ui.text.AnnotatedString(spoken) })
                    }
                overview?.let { Text(it, style = Theme.footnote, color = Theme.fontVeryQuiet, maxLines = 2, overflow = TextOverflow.Ellipsis) }
            }
        }
        end?.let { Box(Modifier.align(Alignment.CenterVertically)) { it() } }
    }
}

/** The rating's star, 10 in the caption line (iOS `Image(icon: "star.fill", size: 10)`). */
private val RatingStar = mapOf("star" to androidx.compose.foundation.text.InlineTextContent(
    androidx.compose.ui.text.Placeholder(12.sp, 12.sp, androidx.compose.ui.text.PlaceholderVerticalAlign.TextCenter)) {
    Symbol(Glyph.StarFilled, 10.dp, color = Theme.fontVeryQuiet)
})

/** Invisible words that keep a line's height, a quiet bar of their width on top. */
@Composable
private fun BarText(text: String, style: androidx.compose.ui.text.TextStyle) = Box {
    Text(text, style = style, color = Color.Transparent, maxLines = 1)
    LoadField(Modifier.matchParentSize().padding(vertical = SwiftlyTokens.Spacing.xs.dp), 3.dp)
}

/** Grid in a scrolling page: no own scroll surface, columns from the width. */
@Composable
private fun <T> Grid(entries: List<T>, columns: (Float) -> Int, spacing: Int, cell: @Composable (T) -> Unit) {
    BoxWithConstraints(Modifier.fillMaxWidth().padding(horizontal = Theme.edgeSpacing).padding(top = 20.dp)) {
        val count = columns(maxWidth.value)
        Column(verticalArrangement = Arrangement.spacedBy(Theme.gridRow)) {
            entries.chunked(count).forEach { rail ->
                Row(horizontalArrangement = Arrangement.spacedBy(spacing.dp)) {
                    rail.forEach { Box(Modifier.weight(1f)) { cell(it) } }
                    repeat(count - rail.size) { Spacer(Modifier.weight(1f)) }
                }
            }
        }
    }
}

@Composable
private fun EmptyHint(text: String) = de.paulherter.swiftly.design.parts.SwiftlyStatusPage(
    de.paulherter.swiftly.design.parts.SwiftlyStatusMode.Empty, Modifier.padding(horizontal = Theme.edgeSpacing),
    de.paulherter.swiftly.design.parts.SwiftlyStatusPlacement.Inline, text = text, look = AppLogin.status)
