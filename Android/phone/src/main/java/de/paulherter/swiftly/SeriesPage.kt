package de.paulherter.swiftly

import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.IntrinsicSize
import de.paulherter.swiftly.shared.Glyph
import androidx.compose.material3.LocalContentColor
import de.paulherter.swiftly.shared.Symbol
import de.paulherter.swiftly.shared.Strength
import android.content.Intent
import android.net.Uri
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.Crossfade
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.scaleIn
import androidx.compose.animation.scaleOut
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.TransformOrigin
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.positionInParent
import androidx.compose.ui.layout.positionInWindow
import androidx.compose.ui.platform.LocalConfiguration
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
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.zIndex
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.window.PopupProperties
import androidx.compose.ui.window.Popup
import androidx.compose.animation.core.MutableTransitionState
import coil3.compose.AsyncImage
import de.paulherter.swiftly.shared.Theme
import de.paulherter.swiftly.shared.Motion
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

data class Season(val id: String, val name: String, val number: Int? = null)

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
                 val overview: String? = null, val rating: String? = null)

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
) {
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
          o.fieldList("staffeln") { Season(it.getString("id"), it.getString("name"), if (it.isNull("nummer") || !it.has("nummer")) null else it.getInt("nummer")) },
          o.fieldText("gewaehlt"),
          o.fieldList("darsteller") { WithAct(it.getString("id"), it.getString("name"), it.fieldText("rolle"), it.fieldText("bild"), it.optString("row_key").ifEmpty { it.getString("id") }) },
          if (o.has("kulisse")) o.fieldText("kulisse") else null, o.fieldText("logo"),
          o.optBoolean("vorab"), o.fieldText("kachelbild"), if (o.has("tmdb") && !o.isNull("tmdb")) o.getLong("tmdb") else null,
          o.has("beleg"), o.optBoolean("staffelpfeil", true), o.fieldText("teilenLink"))
}

internal fun episodesRead(json: String): List<Episode> = JSONArray(json).let { a ->
    (0 until a.length()).map { i ->
        a.getJSONObject(i).let { f ->
            Episode(f.getString("id"), f.getString("titel"), f.fieldText("unterzeile"), f.fieldText("bild"), f.fieldNumber("fortschritt"), f.optBoolean("gesehen"), f.fieldNumber("ab"),
                  f.optString("name"), if (f.isNull("nummer")) null else f.getInt("nummer"),
                  if (f.isNull("laufzeitMin")) null else f.getInt("laufzeitMin"), f.fieldText("restzeit"), f.optJSONObject("kopf")?.toString(),
                  f.optBoolean("fehlt"), f.fieldText("beschreibung"), f.fieldText("bewertung"))
        }
    }
}

/**
 * Mirrors iOS `SeriesDetailView` (narrow variant) and `SeasonTarget`: when an episode comes in,
 * the facade looks up its series and preselects its season.
 * **The core of the page is the single button**: Jellyfin's NextUp answers "episode in progress"
 * and "next unwatched" in one go. From the cache the page appears immediately.
 */
@Composable
fun SeriesPage(app: SwiftlyApplication, target: Destination, open: (Destination) -> Unit, back: () -> Unit) {
    var series by remember(target.id) { mutableStateOf(app.seriesCache[target.id] ?: seriesSeed(app, target.id)) }
    var season by remember(target.id) { mutableStateOf(series?.selected) }
    var episodes by remember(target.id) { mutableStateOf(season?.let { app.episodesCache[it] ?: episodesSeed(app, series?.id ?: target.id, it) }.orEmpty()) }
    /** Play was pressed before the episode was known: the press starts once the series answer names it. */
    var queuedPress by remember(target.id) { mutableStateOf(false) }
    /** Chosen by hand; a reload no longer corrects the season. */
    var selfSelected by remember(target.id) { mutableStateOf(false) }
    var similar by remember(target.id) { mutableStateOf<List<GridTile>?>(null) }
    var similarDisturbed by remember(target.id) { mutableStateOf(false) }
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
    val section = rememberCoroutineScope()
    val context = LocalContext.current
    val jerk = rememberJerk()

    suspend fun episodesLoad(seriesIdentifier: String, seasonIdentifier: String) {
        episodesLoads = true
        try {
            val new = episodesRead(withContext(Dispatchers.IO) { app.rk.episodes(seriesIdentifier, seasonIdentifier).await() })
            app.episodesCache[seasonIdentifier] = new
            if (season == seasonIdentifier) episodes = new
            episodesDisturbed = false
        } catch (e: CancellationException) { throw e } catch (_: Exception) {
            if (season == seasonIdentifier) episodesDisturbed = true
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

    /** **One load for everything**, also after "Mark season watched"; a separate refresh once forgot the schedule on iOS. */
    suspend fun load() {
        section.launch { watchers = watchersLoad(app, target.id) }
        try {
            // Similar titles arrive in the same step as the series (iOS `SeriesDetailView.load`); loading
            // them only after series and episodes made the bottom shift.
            // `null`: the fetch failed.
            val (hasRead, surroundings) = coroutineScope {
                val a = async(Dispatchers.IO) { app.rk.series(target.id).await() }
                val b = async(Dispatchers.IO) {
                    try {
                        val o = JSONObject(app.rk.titleField(target.id).await())
                        o.fieldList("aehnliche") { gridTileRead(it) } to
                            o.fieldList("extras") { Extra(it.getString("id"), it.getString("name"), it.fieldText("bild"), it.fieldText("laufzeit")) }
                    }
                    catch (e: CancellationException) { throw e } catch (_: Exception) { null }
                }
                seriesRead(a.await()) to b.await()
            }
            // Keep the already known schedule until the new one arrives, or the badge row flickers.
            val alt = series
            val new = if (alt != null && alt.state?.id == hasRead.state?.id)
                hasRead.copy(planPresent = alt.planPresent, lossless = alt.lossless, method = alt.method, proofStored = alt.proofStored) else hasRead
            val choice = if (!selfSelected || season == null) new.selected else season
            // **One fade-in, not two.** If no episode is there yet, series and episodes arrive in the same
            // frame; before, the series showed first with placeholders and the list then shrank to the
            // episodes. If the prefetch fails, `episodesLoad` loads afterwards as before.
            val preOff = if (episodes.isEmpty() && choice != null && app.episodesCache[choice] == null) try {
                episodesRead(withContext(Dispatchers.IO) { app.rk.episodes(new.id, choice).await() })
            } catch (e: CancellationException) { throw e } catch (_: Exception) { null } else null
            series = new
            app.seriesCache[target.id] = new
            if (queuedPress) new.state?.let { st -> queuedPress = false; playDefault(app, st.id, st.since, st.head) { jerk(Jerk.Medium) } }
            // Fetch the schedule only now: `planLoad` writes into `series`. Started earlier, `series` was still
            // empty on first open (the episode fetch runs before), the result was lost and the badge missing.
            new.state?.let { st -> section.launch { planLoad(st.id) } } ?: run { planLoaded = true }
            similarDisturbed = surroundings == null
            surroundings?.let { similar = it.first; extras = it.second; if (it.second.isEmpty() && tab == 3) tab = 0 }
            remembered = new.remembered
            watched = new.watched
            if (!selfSelected || season == null) season = choice
            if (preOff != null && choice != null && season == choice) {
                app.episodesCache[choice] = preOff
                episodes = preOff
                episodesDisturbed = false
                episodesLoads = false
            } else season?.let { s -> if (episodes.isEmpty()) app.episodesCache[s]?.let { episodes = it }; episodesLoad(new.id, s) }
            seriesDisturbed = false
        } catch (e: CancellationException) { throw e } catch (_: Exception) { seriesDisturbed = series == null }
    }

    /** Switch first, then ask; if the server says no, revert and report. Then reload: the button shows a different episode. */
    fun episodeToggle(f: Episode) {
        val an = !f.watched
        jerk(Jerk.Lightweight)
        episodes = episodes.map { if (it.id == f.id) it.copy(watched = an, progress = if (an) null else it.progress) else it }
        section.launch {
            val reason = withContext(Dispatchers.IO) { app.rk.watched(f.id, an).await() }
            if (reason.isNotEmpty()) {
                message = errorString(reason)
                episodes = episodes.map { if (it.id == f.id) f else it }
            } else load()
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
        val screen = seerrScreen ?: withContext(Dispatchers.IO) { app.seerr.title("tv", tmdb) }
        seerrScreen = screen
        withContext(Dispatchers.IO) {
            screen.setLibrarySeasons(libraryNumbers)
            try { screen.load() } catch (e: CancellationException) { throw e } catch (_: Exception) {}
        }
        picker = screen.seasonPicker()
        seerrSimilar = try { withContext(Dispatchers.IO) { app.seerr.lists().similar("tv", tmdb) } } catch (e: CancellationException) { throw e } catch (_: Exception) { emptyList() }
    }
    val name = s?.name ?: target.name

    fun toggle(an: Boolean, setDown: (Boolean) -> Unit, question: suspend (String, Boolean) -> String) {
        val id = s?.id ?: return
        jerk(Jerk.Lightweight)
        setDown(an)
        section.launch {
            val reason = withContext(Dispatchers.IO) { question(id, an) }
            if (reason.isNotEmpty()) { setDown(!an); message = errorString(reason) }
            else app.seriesCache.remove(target.id)
        }
    }

    fun trailerStart() {
        section.launch { trailerStart(app, context, target.id)?.let { message = it } }
    }

    // **The header image's colour under the page**, as on the film page (`MoodReason`).
    val mood = rememberImageAudio(s?.headerImage)
    val heroTop = de.paulherter.swiftly.design.parts.rememberHeroTop(scroll)
    Box(Modifier.fillMaxSize().background(Theme.reason)) {
        // The page is the header's haze source (`HeaderAndContent`): the detail header blurs what runs under it.
        HeaderAndContent(header = { DetailHeader(name, { detailStrength(scroll.value.toFloat(), density) }, back, right = shareRight(name, s?.shareLink)) }) { _ ->
        CompositionLocalProvider(LocalImageColor provides true, LocalImageAudio provides mood.tones) {
        Column(Modifier.fillMaxSize().verticalScroll(scroll).moodReason(mood, Theme.heroHeightValue)) {
            Hero(s?.headerImage, name, s?.secondaryLine.orEmpty(), mood,
                 logo = if (app.settings.titleAsLogo) s?.logo else null, tile = s?.tileImage, top = heroTop)

            // iOS `SeriesPageFrame`: `Spacing.xs` on top, `blockGap` between the blocks, `actionGap` between button and row (the
            // film page's values; pruefer runde5 s05 measured the head 20 pt short with 14/8).
            val wide = LocalWide.current
            Column(Modifier.padding(horizontal = Theme.edgeSpacing).padding(top = 4.dp).titleColumn(wide),
                   verticalArrangement = Arrangement.spacedBy(Theme.blockGap)) {
                ProofRow(s != null, s?.proofShown == true, s?.lossless == true, s?.method, s?.rating, s?.sharing, planPending = s != null && !planLoaded)

                // Always exactly one button. While loading it looks ready and says "Loading…"; disabled only
                // once it is certain there is no episode. The player follows.
                // Button and action row form one block: `actionGap` between them, `blockGap` to everything else.
                Column(Modifier.padding(bottom = 8.dp).titleActionBlock(wide), verticalArrangement = Arrangement.spacedBy(Theme.actionGap)) {
                Column(verticalArrangement = Arrangement.spacedBy(9.dp)) {
                    PlayButton(Glyph.Play, s?.buttonText ?: translated("Lädt…"),
                               an = s == null || s.state != null || s.seed, main = true,
                               progress = s?.state?.progress, remaining = s?.state?.remainingTime,
                               // Long press: the versions of the episode the button starts (iPhone `PlayMenu`). Only the state
                               // episode's versions are asked, per press; with one version nothing opens and the hold is swallowed.
                               lengthy = {
                                   val st = s?.state
                                   if (st != null) section.launch {
                                       val episode = withContext(Dispatchers.IO) { runCatching { titleRead(app.rk.title(st.id).await()) }.getOrNull() }
                                       versionMenu(app, episode, st.id, st.since)?.invoke()
                                   }
                               }) {
                        val st = s?.state
                        if (st != null) { jerk(Jerk.Medium); playDefault(app, st.id, st.since, st.head) } else queuedPress = true
                    }
                    if (seriesDisturbed && s == null) DisturbHint(app.serverAddress(), spacingTop = 12.dp,
                        retry = { seriesDisturbed = false; section.launch { load() } })
                }

                // The package's action row (`titleActionRow` on iOS): Merken, Gesehen, Laden, Mehr. Download sits in the row, always
                // via the load selection, also for a season: single episodes must always be selectable. The trailer is never in the row
                // (iOS `SeriesView.moreActions`): the Mehr menu lists it.
                val reportWords by produceState<String?>(null, app.seerrStored()) { value = seerrReportEntry(app) }
                val deleteWords by produceState<String?>(null, app.seerrStored()) { value = seerrDeleteEntry(app) }
                TitleActionRow(listOfNotNull(
                    if (app.settings.watchlist) actionField(if (remembered) Glyph.BookmarkFilled else Glyph.Bookmark, translated("Merkliste"),
                        translated(if (remembered) "Gemerkt (Aktionszeile)" else "Merken (Aktionszeile)"), remembered) { // caption keys of TitleActionRow.swift:35
                        toggle(!remembered, { remembered = it }) { id, an -> app.rk.remember(id, an).await() }
                    } else null,
                    actionField(if (watched) Glyph.CheckmarkCircleFilled else Glyph.CheckmarkCircle, translated("Gesehen"), translated("Gesehen"), watched) {
                        toggle(!watched, { watched = it }) { id, an -> app.rk.watched(id, an).await() }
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
                        app.sheet.value = SheetRequest(name + abbreviation, more.choices + listOfNotNull(reportWords?.let { Choice(MORE_REPORT, it) }, deleteWords?.let { Choice(MORE_DELETE, it) }), null,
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

            Spacer(Modifier.height(22.dp))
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
                    app.sheet.value = SheetRequest(translated("Staffel wählen"), seasons.map { Choice(it.id, seasonLabel(it.name)) }, season) { new -> pick(new) }
                    return
                }
                // The core's rows: seasons the server has switch the page, the others ask for a request (grey, with their state).
                app.sheet.value = SheetRequest(translated("Staffel wählen"), emptyList(), null, carrier = true, content = { close ->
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
                firstLabel = if (seasons.isEmpty()) null else (seasons.firstOrNull { it.id == season }?.name?.let { seasonLabel(it) } ?: translated("Staffel")),
                firstChevron = s?.seasonChevron ?: true, chevronOpen = app.sheet.value?.title == translated("Staffel wählen"),
                onReselect = { seasonSheet() }) { tab = it }

            Crossfade(tab, animationSpec = tween(160), label = "reiter") { r ->
                when (r) {
                    0 -> Column {
                        // No lines between episodes: the image carries the row, 12 above and below.
                        // While loading the area stays empty: never "No episodes", never placeholders.
                        if (episodesDisturbed) DisturbHint(app.serverAddress(), retry = { s?.id?.let { id -> season?.let { st -> section.launch { episodesLoad(id, st) } } } })
                        else if (episodes.isEmpty() && !episodesLoads && s != null && s.seasons.isNotEmpty()) EmptyHint(translated("Keine Folgen in dieser Staffel"))
                        val episodesVisibility by animateFloatAsState(if (episodes.isNotEmpty()) 1f else 0f, Motion.reveal(), label = "folgen")
                        val episodeRow: @Composable (Episode) -> Unit = { f ->
                            // Swipe toggles watched; `SwipeRow` with tick or back arrow.
                            key(f.id) {
                                if (f.missing) {
                                    // No swipe, no menu, no tap: the server has no file for it.
                                    EpisodesRow(f) { }
                                } else
                                SwipeRow(if (f.watched) Glyph.Undo else Glyph.Checkmark,
                                           translated(if (f.watched) "Ungesehen" else "Gesehen"), perform = { episodeToggle(f) }) {
                                    // **Long press: the tile menu**, as on every other episode (`TileMenu`): play,
                                    // watched/unwatched, download, watch together.
                                    val menu = LocalTileMenu.current
                                    val lengthy: (() -> Unit)? = menu?.let { m -> {
                                        m(TileMenuRequest(f.id, f.title, "Episode", f.image, landscape = true, f.subline,
                                                             afterwards = { section.launch { load() } }))
                                    } }
                                    EpisodesRow(f, lengthy = lengthy) { playDefault(app, f.id, f.since, f.head) }
                                }
                            }
                        }
                        Column(Modifier.alpha(episodesVisibility).readColumn(wide, Theme.margin(wide))) {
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
                        if (s != null && folks.isEmpty()) EmptyHint(translated("Keine Besetzung hinterlegt."))
                        else Grid(folks, columns = { width -> maxOf(1, ((width + 14f) / (84f + 14f)).toInt()) }, spacing = 14) { p ->
                            Box(Modifier.fillMaxWidth(), contentAlignment = Alignment.TopCenter) {
                                CastTile(p) { open(Destination(p.id, p.name, "Person", p.role, name)) }
                            }
                        }
                    }
                    3 -> Grid(extras, columns = { width -> maxOf(1, ((width + 12f) / (210f + 12f)).toInt()) }, spacing = 12) { x ->
                        ExtraTile(x) { jerk(Jerk.Medium); app.play.value = PlayRequest(x.id, null) }
                    }
                    else -> {
                        val list = similar
                        if (similarDisturbed && list.isNullOrEmpty() && seerrSimilar.isEmpty()) DisturbHint(app.serverAddress())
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
            WatchedBy(watchers)
            Spacer(Modifier.navigationBarsPadding().height(24.dp))
        }
        }
        }
        HintStrip(message, Modifier.align(Alignment.BottomCenter)) { message = null }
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

/**
 * Mirrors `ExpandList`: season name in row type, arrow only from two seasons. The list grows
 * from top left, 200 wide, 44 below the pill, and sits above the episodes.
 */
@Composable
internal fun SeasonHeader(seasons: List<Season>, selected: String?, opened: Boolean, setOpen: (Boolean) -> Unit,
                         compact: Boolean = false, select: (String) -> Unit) {
    val multiple = seasons.size > 1
    val rotation by animateFloatAsState(if (opened) 180f else 0f, Motion.leap(), label = "pfeil")
    // **A tap on the pill only closes the open list.** It arrived twice: the popup first closed it
    // as a tap outside, then the pill reopened it in the same step (fixed on iOS).
    val closedAround = remember { longArrayOf(0L) }
    // **Compact** in the player's episode layer (mirrors `ExpandList(font: meta + 1, height: 28)`):
    // in place of the meta line, without its own margin; the layer header provides that.
    // `ExpandList(asField:)`: on the series page a field, 34 high, `area`, corner 8, 11 inside,
    // 15 semibold; in the player no surface, 28 high, in meta type.
    val height = if (compact) 28.dp else 34.dp
    // Where the field sits in the window, read when the list opens: it may only reach down to the screen's edge.
    val fieldTop = remember { floatArrayOf(0f) }
    Box((if (compact) Modifier.zIndex(10f) else Modifier.fillMaxWidth().zIndex(10f).padding(start = Theme.edgeSpacing, top = 7.dp, bottom = 7.dp))
            .onGloballyPositioned { fieldTop[0] = it.positionInWindow().y }) {
        // iPhone `ExpandList`: a capsule 30 high with 12 inside, hit area widened back to 44 (7 above and below,
        // taken off the 14 around it, so the layout stays where it was).
        Row((if (compact) Modifier.tapOn { if (multiple && android.os.SystemClock.uptimeMillis() - closedAround[0] > 300) setOpen(!opened) }.heightIn(min = height)
             else Modifier.tapOn { if (multiple && android.os.SystemClock.uptimeMillis() - closedAround[0] > 300) setOpen(!opened) }.padding(vertical = 7.dp).heightIn(min = 30.dp))
                .then(if (compact) Modifier else Modifier.clip(androidx.compose.foundation.shape.CircleShape).background(buttonArea(LocalImageColor.current)).padding(horizontal = 12.dp)),
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(7.dp)) {
            Text(seasons.firstOrNull { it.id == selected }?.name?.let { seasonLabel(it) } ?: translated("Staffel"),
                 style = if (compact) Theme.small.copy(fontSize = 13.sp, fontWeight = FontWeight.SemiBold) else Theme.listTitle,
                 color = Theme.font)
            if (multiple) Symbol(Glyph.AngleDown, 11.dp, Modifier.graphicsLayer { rotationZ = rotation },
                                color = if (compact) Theme.fontVeryQuiet else Theme.font, strength = Strength.Semibold, description = translated("Öffnet die Auswahl"))
        }
        // **Above the episodes, not between them.** A popup has no height in the page and stays
        // tappable; a drawing outside the header row would get no taps.
        val condition = remember { MutableTransitionState(false) }
        condition.targetState = opened
        if (condition.currentState || condition.targetState) {
            val density = LocalDensity.current
            // 16 margin in the popup for the motion; the list sits 6 below the field.
            val margin = with(density) { 16.dp.roundToPx() }
            val bottom = with(density) { (height + 6.dp + (if (compact) 0.dp else 7.dp)).roundToPx() }
            Popup(offset = IntOffset(-margin, bottom - margin), onDismissRequest = { closedAround[0] = android.os.SystemClock.uptimeMillis(); setOpen(false) },
                  properties = PopupProperties(focusable = false)) {
                AnimatedVisibility(condition, Modifier.padding(16.dp),
                    enter = de.paulherter.swiftly.shared.Motion.orFade(de.paulherter.swiftly.shared.motionReduced(), fadeIn(Motion.leap()) + scaleIn(Motion.leap(), initialScale = 0.94f, transformOrigin = TransformOrigin(0f, 0f))),
                    exit = de.paulherter.swiftly.shared.Motion.orFade(de.paulherter.swiftly.shared.motionReduced(), fadeOut(Motion.leap()) + scaleOut(Motion.leap(), targetScale = 0.94f, transformOrigin = TransformOrigin(0f, 0f)))) {
                // **As wide as the longest name, at least 180**; a fixed 200 left a gap on the right.
                // Corner 10, no shadows.
                // **Over an image colour, in the page's colour:** opaque because episodes sit below, but in the
                // page's tone at this spot, with the white of the other surfaces on top. A fixed grey looked
                // foreign.
                val tones = LocalImageAudio.current
                val reason = if (LocalImageColor.current && tones.isNotEmpty()) remember(tones) { imageColor(tones, 0.2, 0.55) } else null
                // **Scrolls only when it has to:** a short list is as tall as before; a taller one (ten seasons, a
                // phone on its side in the player) stops at the screen's edge and opens with the selected one in view.
                val room = (LocalConfiguration.current.screenHeightDp.dp - with(density) { fieldTop[0].toDp() } - height - 6.dp - 32.dp - 24.dp)
                    .coerceAtLeast(0.dp)
                val scroll = rememberScrollState()
                // Top and height of the selected row, measured in the first layout; then the list scrolls it to the middle.
                val selectedRow = remember { IntArray(2) }
                val roomPx = with(density) { room.roundToPx() }
                LaunchedEffect(Unit) {
                    withFrameNanos { }
                    scroll.scrollTo(selectedRow[0] + selectedRow[1] / 2 - roomPx / 2)
                }
                Column(Modifier.width(IntrinsicSize.Max).widthIn(min = 180.dp).heightIn(max = room).clip(smoothRoundedShape(Theme.corner))
                        .background(Theme.area).then(if (reason != null) Modifier.background(reason).background(surfaceTranslucent) else Modifier)
                        .verticalScroll(scroll)) {
                    seasons.forEach { st ->
                        val an = st.id == selected
                        // Tick on the left, always reserved; selected white, otherwise quiet: 15 semibold, 14/9 inside.
                        Row(Modifier.fillMaxWidth().then(if (an) Modifier.onGloballyPositioned { selectedRow[0] = it.positionInParent().y.toInt(); selectedRow[1] = it.size.height } else Modifier)
                                .pressRow { setOpen(false); select(st.id) }.padding(horizontal = 14.dp, vertical = 9.dp),
                            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                            Box(Modifier.width(18.dp), contentAlignment = Alignment.Center) {
                                if (an) Symbol(Glyph.Checkmark, 15.dp, color = Theme.font, strength = Strength.Semibold)
                            }
                            Text(st.name, style = Theme.listTitle, color = if (an) Theme.font else Theme.fontQuiet, maxLines = 1)
                        }
                    }
                }
                }
            }
        }
    }
}

/**
 * Mirrors `EpisodesRow`: image 148 × 83 (`episodeWidth` x `episodeHeight`), title "3. Name" on two lines, remaining or total time below.
 * **Watched steps back** instead of disappearing: image and title dimmed, tick on the image.
 * Bar and tick together would be the same information twice.
 */
@Composable
internal fun EpisodesRow(f: Episode, end: (@Composable () -> Unit)? = null, lengthy: (() -> Unit)? = null, ongoing: Boolean = false, perform: () -> Unit) {
    val recede by animateFloatAsState(if (f.missing) 0.55f else 1f, tween(200), label = "fehlt")
    val rowModifier = (if (lengthy != null) Modifier.pressRowLong(lengthy, perform) else Modifier.pressRow(perform)).let {
        if (f.missing) Modifier.alpha(recede).semantics(mergeDescendants = true) { stateDescription = translated("Nicht auf dem Server"); disabled() } else it.alpha(recede)
    }
    EpisodesRowsLayout(rowModifier, f.title, f.subline, if (f.watched) Theme.fontQuiet else Theme.font, end = end,
        rating = f.rating, overview = f.overview) {
        // **Watched only gets darker, not transparent** (`Gesehenhaken`, `colorMultiply`): with opacity
        // the background shone through, and on a page in image colour every watched still took on its tint.
        // The running episode in the player: a larger picture, no surface (`EpisodesRow.ongoing`).
        val width = if (ongoing) Theme.episodeWidthOngoing else Theme.episodeWidth
        Box(Modifier.size(width, width * (Theme.episodeHeight.value / Theme.episodeWidth.value)).clip(smoothRoundedShape(Theme.cornerTile)).background(Theme.area)) {
            AsyncImage(model = f.image, contentDescription = null, contentScale = ContentScale.Crop,
                       colorFilter = if (f.watched) WATCHED_DIM else null, modifier = Modifier.fillMaxSize())
            // Bar and tick together would be the same information twice.
            if (!f.watched) f.progress?.takeIf { it > 0 }?.let { ProgressBar(it, Modifier.align(Alignment.BottomStart)) }
            if (f.watched) WatchedCheckmark()
        }
    }
}

/** Mirrors iOS `EpisodesRowsLayout`, the layout of an episode row; on iOS the season view's placeholder shares it. */
@Composable
internal fun EpisodesRowsLayout(modifier: Modifier, title: String, subline: String?, titleColor: Color,
                               end: (@Composable () -> Unit)? = null, rating: String? = null, overview: String? = null,
                               image: @Composable () -> Unit) {
    Row(Modifier.fillMaxWidth().then(modifier).padding(horizontal = Theme.edgeSpacing, vertical = 14.dp),
        horizontalArrangement = Arrangement.spacedBy(12.dp)) {
        image()
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(3.dp)) {
            // Row with image: title 15 semibold, subline 12.
            // Two lines like `.lineLimit(2)` on iOS; the image beside it is taller than two lines, so rows keep their height.
            Text(title, style = Theme.listTitle, color = titleColor, maxLines = 2, overflow = TextOverflow.Ellipsis)
            // The rating follows the time on the same caption line.
            // Two lines with an ellipsis: at a large font scale one line clipped the rating mid-glyph. TalkBack reads
            // "Bewertung 8,1" instead of the star symbol.
            listOfNotNull(subline, rating?.let { "★ $it" }).takeIf { it.isNotEmpty() }
                ?.let { line ->
                    val spoken = listOfNotNull(subline, rating?.let { translated("Bewertung %@", it) }).joinToString(", ")
                    Text(line.joinToString("  "), style = Theme.small, color = Theme.fontVeryQuiet, maxLines = 2,
                         overflow = TextOverflow.Ellipsis,
                         // As text, not contentDescription: in the merged row a description would hide the title.
                         modifier = Modifier.clearAndSetSemantics { text = androidx.compose.ui.text.AnnotatedString(spoken) })
                }
            overview?.let { Text(it, style = Theme.small, color = Theme.fontVeryQuiet, maxLines = 2, overflow = TextOverflow.Ellipsis) }
        }
        end?.let { Box(Modifier.align(Alignment.CenterVertically)) { it() } }
    }
}

/** Grid in a scrolling page: no own scroll surface, columns from the width. */
@Composable
private fun <T> Grid(entries: List<T>, columns: (Float) -> Int, spacing: Int, cell: @Composable (T) -> Unit) {
    BoxWithConstraints(Modifier.fillMaxWidth().padding(horizontal = Theme.edgeSpacing).padding(top = 20.dp)) {
        val count = columns(maxWidth.value)
        Column(verticalArrangement = Arrangement.spacedBy(20.dp)) {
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
private fun EmptyHint(text: String) {
    Text(text, style = Theme.body.copy(textAlign = TextAlign.Center), color = Theme.fontVeryQuiet,
         modifier = Modifier.fillMaxWidth().padding(top = 40.dp, start = Theme.edgeSpacing, end = Theme.edgeSpacing))
}
