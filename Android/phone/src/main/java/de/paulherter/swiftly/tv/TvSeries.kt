package de.paulherter.swiftly.tv

import de.paulherter.swiftly.playOnChosen
import de.paulherter.swiftly.shared.Glyph
import de.paulherter.swiftly.shared.Symbol
import de.paulherter.swiftly.shared.Strength
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.LocalBringIntoViewSpec
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.foundation.focusGroup
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusProperties
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.unit.dp
import de.paulherter.swiftly.*
import de.paulherter.swiftly.shared.Theme
import de.paulherter.swiftly.shared.translated
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.async
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.future.await
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONObject

/** A season's name as tvOS says it (`shownName`): by its number, whatever the server calls it; without one, or for the specials, the server's name. */
internal fun tvSeasonName(s: Season): String = s.name

/** The server answered and the season has no episodes (tvOS `SeriesView.episodesStrip`, `.empty`): the symbol, the title and "Erneut versuchen". */
@Composable
internal fun TvSeasonEmpty(seasons: Boolean, retry: () -> Unit) =
    TvEmpty(translated(if (seasons) "Keine Folgen in dieser Staffel" else "Keine Folgen"), "", Glyph.Pile,
            button = translated("Erneut versuchen") to retry, top = 16.dp)

/**
 * Mirrors tvOS `SeriesView`. **No tabs**: episodes, cast and similar titles stack like the rows of
 * the home page. Episodes are a horizontal strip of landscape tiles like "Continue watching"; the
 * season changes via a pill next to the row title.
 * **The first focus belongs to the main button, not to an episode.** The header is the same as on
 * the film page (`TvDetailHeader` in `TvTitle.kt`), otherwise the two pages drift apart again.
 */
@OptIn(ExperimentalFoundationApi::class, androidx.compose.ui.ExperimentalComposeUiApi::class)
@Composable
fun TvSeries(app: SwiftlyApplication, target: Destination, open: (Destination) -> Unit) {
    val context = androidx.compose.ui.platform.LocalContext.current
    var s by remember(target.id) { mutableStateOf(app.seriesCache[target.id] ?: de.paulherter.swiftly.seriesSeed(app, target.id)) }
    val playsNow = app.play.value != null
    val run = rememberCoroutineScope()
    var season by remember(target.id) { mutableStateOf(s?.selected) }
    /** Chosen by hand: then no reload corrects the season anymore (as in `SeriesPage`). */
    var selfSelected by remember(target.id) { mutableStateOf(false) }
    val strips = remember(target.id) { SeasonEpisodes(season?.let { app.episodesCache[it] ?: de.paulherter.swiftly.episodesSeed(app, s?.id ?: target.id, it) }.orEmpty()) }
    val episodes = strips.list
    /** The series did not arrive on first load; before, "Loading…" never ended. */
    var disrupted by remember(target.id) { mutableStateOf(false) }
    /** The first load is over without an answer: what is stored of the series counts now. */
    var answered by remember(target.id) { mutableStateOf(false) }
    var cause by remember(target.id) { mutableStateOf<String?>(null) }
    var similar by remember(target.id) { mutableStateOf<List<GridTile>>(emptyList()) }
    var watchers by remember(target.id) { mutableStateOf<List<de.paulherter.swiftly.Watcher>>(emptyList()) }
    var extras by remember(target.id) { mutableStateOf<List<Extra>>(emptyList()) }
    /** The server gave no answer for the similar titles, which is not "there are none". */
    var similarFailed by remember(target.id) { mutableStateOf(false) }
    var similarCause by remember(target.id) { mutableStateOf<String?>(null) }
    /** The header cut the description; "Beschreibung" in the "..." menu shows it whole. */
    var descriptionCut by remember(target.id) { mutableStateOf(false) }
    var descriptionOpen by remember(target.id) { mutableStateOf(false) }

    val presses = remember(target.id) { PressedMarks() }

    // **The plan arrives later, as on the phone** (`SeriesPage.planLoad`): `Kern.series` does not
    // deliver it, because `PlaybackInfo` takes seconds for a freshly probed file and the whole page
    // would wait. Without this follow-up the Direct Play badge in the header was always off on TV
    // (`planPresent` stayed `false`).
    fun planAccept(json: String?) {
        val o = json?.let { runCatching { JSONObject(it) }.getOrNull() } ?: return
        s?.let { alt ->
            val new = alt.copy(planPresent = o.has("methode"), lossless = o.optBoolean("lossless"), method = o.fieldText("methode"))
            s = new; app.seriesCache[target.id] = new
        }
    }
    /** Only for a manual season change; the first load fetches the episodes in `load`. */
    suspend fun episodesLoad(sid: String, stf: String) {
        strips.load({ season == stf }) { episodesRead(withContext(Dispatchers.IO) { app.rk.episodes(sid, stf).await() }) }
            ?.let { app.episodesCache[stf] = it }
    }
    // How many loads are on their way, also behind a page that stands.
    var running by remember(target.id) { mutableIntStateOf(0) }
    /**
     * **One load, one fade-in** (mirrors iOS `SeriesDetailView.load` and phone `SeriesPage.load`).
     * Series with state and seasons, similar titles and the chosen season's episodes arrive together
     * and appear in the same frame. Before, the page set each response separately: first header and
     * cast, then the episodes, and finally "Similar" slid in below. The plan runs alongside and only
     * sets the badge in the header, whose space is already there. If one part fails, its old state
     * stays.
     */
    suspend fun load() {
        val begun = presses.loadBegins()
        run.launch { watchers = de.paulherter.swiftly.watchersLoad(app, target.id) }
        running++
        try {
            val (hasRead, surroundings) = coroutineScope {
                val a = async(Dispatchers.IO) { app.rk.series(target.id).await() }
                val b = async(Dispatchers.IO) {
                    try { de.paulherter.swiftly.TitleField.read(JSONObject(app.rk.titleField(target.id).await())) }
                    catch (e: CancellationException) { throw e } catch (e: Exception) { de.paulherter.swiftly.TitleField.failed(e) }
                }
                seriesRead(a.await()) to b.await()
            }
            val alt = s
            // Keep the already known plan until the new one is there, otherwise the badge flickers.
            val read = if (alt != null && alt.state?.id == hasRead.state?.id)
                hasRead.keepingSeasons(alt).copy(planPresent = alt.planPresent, lossless = alt.lossless, method = alt.method, proofStored = alt.proofStored) else hasRead.keepingSeasons(alt)
            val plan = read.state?.let { st ->
                run.async(Dispatchers.IO) { try { app.rk.plan(st.id).await() } catch (e: CancellationException) { throw e } catch (_: Exception) { null } }
            }
            val choice = if (selfSelected && season != null) season else read.selected
            var episodesFailure: Exception? = null
            val fetched = choice?.let { w ->
                try { episodesRead(withContext(Dispatchers.IO) { app.rk.episodes(read.id, w).await() }) }
                catch (e: CancellationException) { throw e } catch (e: Exception) { episodesFailure = e; null }
            }
            // From here without interruption: everything lands in the same frame.
            val new = presses.over(read, begun)
            s = new
            app.seriesCache[target.id] = new
            surroundings.similar?.let { similar = it }
            similarFailed = surroundings.similar == null
            similarCause = surroundings.cause
            // Only what the server lists as extras: the trailer is not a tile of this row (tvOS `SeriesView.extras` = `more.extras`).
            surroundings.extras?.let { extras = it }
            // If the user has chosen a season in the meantime, the list belongs to that choice.
            if (!selfSelected || season == null || season == choice) {
                season = choice
                val failure = episodesFailure
                if (fetched != null && choice != null) { app.episodesCache[choice] = fetched; strips.arrived(fetched) }
                else if (failure != null) strips.failed(failure) else strips.none()
            }
            plan?.let { p -> run.launch { planAccept(p.await()) } }
            disrupted = false
            cause = null
        } catch (e: CancellationException) { throw e } catch (e: Exception) {
            cause = de.paulherter.swiftly.failureWord(e)
            similarCause = null // older than this answer
            answered = true
            if (s != null) strips.failed(e)
            disrupted = s == null
        } finally { running-- }
    }
    // Also after the end report: only then does the server know the position (`playbackEnded`).
    LaunchedEffect(target.id, playsNow, app.playbackEnded.intValue, app.watchStateChanged.intValue) {
        if (!playsNow) load()
    }
    // Also the switches that decide which seasons and episodes there are ("Fehlende Folgen zeigen", F-426); the page stands until the answer is there.
    LaunchedEffect(target.id) { de.paulherter.swiftly.followListsStale(app, { running > 0 }) { load() } }
    val series = s
    // The running episode first: whoever keeps watching should not have to search for it.
    val strip = rememberLazyListState()
    // **Not while focus is in the row**: `episodes` is replaced after every reload (back from the player,
    // watched state, tile menu), and the jump to the running episode would pull the row away from under
    // the focused tile.
    var stripFocused by remember { mutableStateOf(false) }
    // **Only when the episode would be off screen** (tvOS `EpisodesStrip.approach`): moving E2 to the front hid E1, where the
    // iPad shows both. Then the row scrolls it to the front, and near the end the row stops at its last tile (LazyRow clamps).
    val screenWidth = androidx.compose.ui.platform.LocalConfiguration.current.screenWidthDp.dp
    val shown = ((screenWidth - TvTheme.edgePage * 2 + TvTheme.tileSpacing) / (TvTheme.landscapeWidth + TvTheme.tileSpacing)).toInt()
    LaunchedEffect(episodes, series?.state?.id) {
        val i = episodes.indexOfFirst { it.id == series?.state?.id }
        if (stripFocused || i < 0) return@LaunchedEffect
        strip.scrollToItem(if (i < shown) 0 else i)
    }
    // Entering the row from above lands on the episode where playback continues (tvOS `EpisodesStrip` `nextWith`), the one at the
    // row's front, not on whatever tile is geometrically under the Play button.
    val resumeTile = remember { FocusRequester() }
    // Season title and its episodes are one region: Up from any episode visits "Staffel ⌄" (tvOS `SeriesView`).
    val seasonButton = remember { FocusRequester() }
    val main = firstFocus()
    /** The focus lies on "Erneut versuchen" of the strip or of the similar titles. */
    var noticeFocused by remember(target.id) { mutableStateOf(false) }
    // All parts, not only the one that says so (F-433). The button goes with the answer, before the next frame: the focus waits on the season's
    // title, or on the head's button, as after a press.
    de.paulherter.swiftly.AsksWhenServerSilent(app, de.paulherter.swiftly.partsSilent(cause, strips.cause, similarCause)) {
        load()
        if (noticeFocused && !de.paulherter.swiftly.partsSilent(cause, strips.cause, similarCause)) runCatching {
            noticeFocused = false
            (if (s?.seasons.orEmpty().isNotEmpty() || s?.seasonChevron != false) seasonButton else main).requestFocus()
        }
    }
    /** Only a trailer the TV can play is offered in "Mehr" (tvOS `hasTrailer`). */
    var hasTrailer by remember(target.id) { mutableStateOf(false) }
    LaunchedEffect(target.id) { hasTrailer = trailerPlayable(app, target.id) }
    // As `TvDetail`: until `Kern.series` answers, the header from the home page (`TvPreOff`).
    val preOff = remember(target.id) { TvHandoff.of(target.id) }
    val name = series?.name ?: preOff?.title ?: target.name
    // Backdrop and ground are drawn by `TvMain` (`TvBackdropsLayer`), same address as on home.
    TvBackdropReport(series?.let { it.backdrop ?: it.headerImage }, ready = series != null)
    // **The picture scrolls with the page** (tvOS `DetailHeader.shell`: the backdrop hangs in the header's background, inside the
    // scroll view): `TvMain` keeps the tinted ground and stops drawing its fixed copy, the header draws it in the content.
    val backdropOwn = series?.let { it.backdrop ?: it.headerImage } ?: preOff?.backdrop
    TvScrollingBackdrop.claim()

    // Mirrors `SeriesView.inFade` on tvOS, same approach as `TvDetail`: backdrop and header
    // info (title/details/description) show immediately, button row and rows fade in.
    // Why `rememberTvFadeIn` and not `animateFloatAsState`: see there (TvStyle.kt).
    val inFade = rememberTvFadeIn(target.id)
    val fadeInAlpha = { inFade.value }
    // Mirrors the `MainView.errorMessage` band, wired like on the phone (`SeriesPage.meldung`);
    // Android has no shared error source like `AppModel.errorMessage`, hence its own state.
    var message by remember { mutableStateOf<String?>(null) }

    /** Switch first, then ask; if the server says no, only this mark goes back (the page may have loaded meanwhile), and the page says why. */
    fun press(mark: PageMark, an: Boolean, question: suspend () -> String) {
        s = s?.marked(mark, an)
        val press = presses.pressed(mark, an)
        run.launch {
            val reason = withContext(Dispatchers.IO) { question() }
            val now = if (reason.isNotEmpty()) presses.refused(press) else presses.saved(press)
            s = s?.marked(mark, now)
            if (reason.isNotEmpty()) message = errorString(reason)
            app.seriesCache[target.id]?.let { app.seriesCache[target.id] = it.marked(mark, now) }
        }
    }

    Box(Modifier.fillMaxSize()) {
        TvSectionPage { a ->
                // The core's worded parts as one facts line, as tvOS reads it ("2020 · 2 Staffeln · Drama, Krimi"). One season is
                // counted like any number ("1 Staffel"), not named: the core's rule in `SeriesVm::secondary_line`, the loaded seasons
                // first, else the count the series came with.
                TvDetailHeader(name, if (series != null) listOfNotNull(series.year,
                                         (if (series.seasons.isNotEmpty()) series.seasons.size else series.seasonCount)
                                             ?.let { translated("%lld Staffeln", it) },
                                         series.genres)
                                         .filter { it.isNotBlank() }.joinToString(" · ") else preOff?.details.orEmpty(),
                             if (series != null) series.rating else preOff?.rating,
                             if (series != null) series.sharing else preOff?.sharing,
                             if (series != null) series.description else preOff?.description,
                             directPlayFlag = series?.proofShown == true && series.lossless,
                             hint = if (series?.proofShown == true && !series.lossless) series.method else null,
                             buttonAlpha = fadeInAlpha, modifier = Modifier.tvSection(a, "kopf", TvSectionKind.Header),
                             logo = if (app.settings.titleAsLogo) series?.logo else null,
                             heroTrim = 15.dp /* 40 pt on tvOS, less 5 dp: the season's name stands higher in its line box than a row's name */,
                             scrollingBackdrop = backdropOwn, backdropStand = series?.tileImage, onDescriptionCut = { descriptionCut = it }) {
                    // Until the core knows the words the button is empty, dimmed and as wide as usual (tvOS `SeriesView`), and still a focus target.
                    // Mirrors `SeriesView.starte`: without a plan it reports instead of silently doing nothing.
                    val words = series?.buttonText?.ifEmpty { null }
                    TvButton(words ?: "Abspielen S1 · F1", Glyph.Play, Modifier.focusRequester(main), play = true,
                            released = words != null, wordsPending = words == null, progress = series?.state?.let { st -> st.progress.takeIf { st.resume } },
                            // Long OK or the menu key: the versions of the episode this button starts, nothing else (tvOS `versionsNext`,
                            // phone `SeriesPage`). A series has no versions of its own, so the state episode is asked per press;
                            // with one version nothing opens and the held OK is swallowed.
                            lengthy = {
                                val st = series?.state
                                if (st != null) run.launch {
                                    val episode = withContext(Dispatchers.IO) {
                                        runCatching { de.paulherter.swiftly.titleRead(app.rk.title(st.id).await()) }.getOrNull()
                                    }
                                    de.paulherter.swiftly.versionMenu(app, episode, st.id, st.since)?.invoke()
                                }
                            }) {
                        val st = series?.state
                        if (st != null && (series?.planPresent == true || series?.seed == true)) de.paulherter.swiftly.playDefault(app, st.id, st.since)
                        else if (st != null) message = translated("Der Server hat keine Datei zu dieser Folge.")
                    }
                    if (app.settings.watchlist) {
                        val marked = de.paulherter.swiftly.watchlistMark(series != null, series?.seed == true, answered, series?.remembered == true)
                        TvButton(null, if (marked == true) Glyph.BookmarkFilled else Glyph.Bookmark, height = TvTheme.playHeight,
                                description = translated("Merkliste"), active = marked == true) {
                            val alt = series ?: return@TvButton
                            val an = de.paulherter.swiftly.watchlistPress(marked) ?: return@TvButton
                            press(PageMark.Watchlist, an) { app.rk.remember(alt.id, an).await() }
                        }
                    }
                    // **`TvMoreButton` instead of `app.sheet`**: on tvOS the menu opens directly under the button,
                    // not as a panel at the right edge (see the doc comment in `TvTitle.kt`).
                    val alt = series
                    if (alt != null) {
                        val row = TvRowActions.forSeries(alt.state != null, app.gemeinsam.value.mayCreate)
                        // Watched sits in the row (tvOS: Play, Merkliste, Gesehen, Mehr); Von vorn, Shuffle and Gemeinsam schauen are in Mehr.
                        val watchedSwap: () -> Unit = { press(PageMark.Watched, !alt.watched) { app.rk.watched(alt.id, !alt.watched).await() } }
                        TvButton(null, if (alt.watched) Glyph.CheckmarkCircleFilled else Glyph.CheckmarkCircle, height = TvTheme.playHeight,
                                description = translated("Gesehen"), active = alt.watched, perform = watchedSwap)
                        val more = tvMore(app, series = true, planKnown = alt.state != null, begun = alt.state?.resume == true, together = row.together,
                                          trailer = hasTrailer, watched = alt.watched, descriptionCut = descriptionCut)
                        TvMoreButton(more) { choice ->
                            if (choice == TV_MORE_WATCHED) { watchedSwap(); return@TvMoreButton }
                            if (choice == TV_MORE_DESCRIPTION) { descriptionOpen = true; return@TvMoreButton }
                            run.launch {
                                when (choice) {
                                    TV_MORE_TRAILER -> trailerStart(app, context, target.id, canOpenWeb = false)?.let { message = it }
                                    "vonvorn" -> alt.state?.let { st ->
                                        if ((series?.planPresent == true || series?.seed == true)) de.paulherter.swiftly.playDefault(app, st.id, null)
                                        else message = translated("Der Server hat keine Datei zu dieser Folge.")
                                    }
                                    // Mirrors `TitleActions.forSeries`: without a next episode it reports.
                                    "naechste" -> alt.state?.let { st ->
                                        val afterThat = withContext(Dispatchers.IO) { app.rk.episodeAfter(st.id, alt.id).await() }
                                        if (afterThat.isNotEmpty()) de.paulherter.swiftly.playDefault(app, afterThat, null)
                                        else message = translated("Danach kommt nichts mehr.")
                                    }
                                    "metadaten" -> {
                                        val reason = withContext(Dispatchers.IO) { app.rk.metadataRefresh(alt.id).await() }
                                        message = if (reason.isEmpty()) translated("Der Server liest die Metadaten neu ein.") else errorString(reason)
                                    }
                                    TV_MORE_SHUFFLE -> {
                                        // Same as the phone: mixes all episodes once (`ShuffleRun` in the package).
                                        val first = withContext(Dispatchers.IO) { app.rk.shuffleStart(alt.id).await() }
                                        if (first.isNotEmpty()) de.paulherter.swiftly.playDefault(app, first, 0.0)
                                        else message = translated("Die Folge konnte nicht geladen werden.")
                                    }
                                    TV_MORE_TOGETHER -> alt.state?.let { st ->
                                        tvCreateOpen(app, st.id,
                                            if (st.season != null && st.episode != null) sharedTitleRow("", alt.name, st.season, st.episode) else alt.name)
                                    }
                                    else -> alt.state?.let { st -> app.playOnChosen(choice, st.id) }
                                }
                            }
                        }
                    } else {
                        TvButton(null, Glyph.More, height = TvTheme.playHeight, description = translated("Mehr")) {}
                    }
                }

                // `bottom = 16.dp`: tvOS `seasonRowRunOut` (32 pt), so the next row's title starts below the screen edge, not cut off at it.
                Column(Modifier.tvSection(a, "folgen", TvSectionKind.NearHeader).padding(top = TvTheme.railsSpacing - TvTheme.railsPadding, bottom = 16.dp).tvEnters(fadeInAlpha)) {
                    Row(Modifier.padding(start = TvTheme.edgePage), verticalAlignment = Alignment.CenterVertically) {
                        val list = series?.seasons.orEmpty()
                        // Always shown, also for one season and before the list is there ("Staffel 1" as fallback): the
                        // button is always a menu and its arrow the core's rule (`SeasonsPart.chevron`), so nothing joins later.
                        if (list.isNotEmpty() || series?.seasonChevron != false) {
                            val label = (list.firstOrNull { it.id == season } ?: list.firstOrNull())?.let(::tvSeasonName) ?: translated("Staffel 1")
                            // The menu opens right below the pill and starts on the current season (as the library's pills do).
                            // The title IS the season button (tvOS `SeriesView`): Down from Play visits it first, then the first episode.
                            if (list.isEmpty()) TvSeasonTitle(label, Modifier.focusRequester(seasonButton), canFocus = true) {}
                            else TvCapsuleWithPanel(label, null, list.map { Choice(it.id, tvSeasonName(it)) }, season.orEmpty(),
                                                    seasonTitle = true, canFocus = true, capsule = seasonButton) { w ->
                                season = w; selfSelected = true
                                strips.show(app.episodesCache[w].orEmpty())
                                series?.id?.let { sid -> run.launch { episodesLoad(sid, w) } }
                            }
                        }
                    }
                    // One stack as on tvOS: loading / empty / strip share the same height, so the cast below does
                    // not jump back and forth on a season change.
                    val spaceHeight = TvTheme.landscapeHeight + TvTheme.railsPadding * 2 + 40.dp
                    when {
                        // The button goes with the failure, so the focus moves to the head's button first (Apple TV has the same retry here).
                        disrupted && series == null -> TvDisruption(app, cause, buttonModifier = Modifier.onFocusChanged { noticeFocused = it.isFocused }, retry = { runCatching { main.requestFocus() }; disrupted = false; run.launch { load() } })
                        // The season did not come (tvOS `DisturbState` in `episodesStrip`): never "Keine Folgen", which only the server can say.
                        // The whole page asks again, so a series that came from memory gets its seasons too. The focus waits on the season's title.
                        strips.disrupted -> Box(Modifier.heightIn(min = spaceHeight)) {
                            TvDisruption(app, strips.cause, buttonModifier = Modifier.onFocusChanged { noticeFocused = it.isFocused }, top = 16.dp, retry = { runCatching { seasonButton.requestFocus() }; strips.begin(); run.launch { load() } })
                        }
                        strips.loads -> Box(Modifier.padding(start = TvTheme.edgePage, top = TvTheme.titleSpacing - TvTheme.seasonTitleTuck).height(spaceHeight))
                        // The button goes while the page asks again: the focus waits on the season's title, or on the head's button where there is none.
                        episodes.isEmpty() -> Box(Modifier.heightIn(min = spaceHeight)) {
                            val seasons = series?.seasons.orEmpty().isNotEmpty()
                            TvSeasonEmpty(seasons) {
                                runCatching { (if (seasons || series?.seasonChevron != false) seasonButton else main).requestFocus() }
                                strips.begin(); run.launch { load() }
                            }
                        }
                        // Own horizontal bring-into-view (the page turns off the vertical one): `TvStaticRail`. A
                        // fully visible episode does not move the row, otherwise it would drift one episode further out
                        // of the header line with every Down.
                        else -> CompositionLocalProvider(LocalBringIntoViewSpec provides TvStaticRail) {
                            LazyRow(state = strip, modifier = Modifier.onFocusChanged { stripFocused = it.hasFocus }
                                        // tvOS: Down from Play visits "Staffel" first (one focus section with the strip), Down from there lands on the first episode, Up from an episode on "Staffel".
                                        .focusProperties { exit = { d -> if (d == androidx.compose.ui.focus.FocusDirection.Up) seasonButton else FocusRequester.Default } }.focusGroup(), contentPadding = PaddingValues(start = TvTheme.edgePage, end = TvTheme.edgePage, top = TvTheme.titleSpacing - TvTheme.seasonTitleTuck, bottom = TvTheme.railsPadding),
                                    horizontalArrangement = Arrangement.spacedBy(TvTheme.tileSpacing)) {
                                items(episodes, key = { it.id }) { f ->
                                    // Long OK or the menu key: the tile menu, as on every other episode.
                                    val menu = de.paulherter.swiftly.LocalTileMenu.current
                                    val lengthy: (() -> Unit)? = menu?.let { m -> {
                                        m(de.paulherter.swiftly.TileMenuRequest(f.id, f.name.ifEmpty { f.title }, "Episode",
                                            f.image, true, f.subline, resumeSeconds = f.since, watchKnown = true, watched = f.watched, started = KernRules.begun(f.since),
                                            afterwards = { series?.id?.let { sid -> season?.let { st -> run.launch { episodesLoad(sid, st) } } } }))
                                    } }
                                    TvEpisodesTile(f, if (f.id == series?.state?.id) Modifier.focusRequester(resumeTile) else Modifier,
                                                   lengthy = if (f.missing) null else lengthy) {
                                        if (f.missing) message = translated("Der Server hat keine Datei zu diesem Titel.")
                                        else de.paulherter.swiftly.playDefault(app, f.id, f.since)
                                    }
                                }
                            }
                        }
                    }
                }
                val folks = series?.actors.orEmpty()
                if (folks.isNotEmpty()) TvCastStrip(folks, Modifier.tvEnters(fadeInAlpha).tvSection(a, "besetzung")) { p ->
                    open(Destination(p.id, p.name, "Person", p.role, name))
                }
                if (similar.isNotEmpty()) TvStrip(translated("Ähnliches"), Modifier.tvEnters(fadeInAlpha).tvSection(a, "aehnliche")) {
                    items(similar, key = { it.rowKey }) { k -> TvTitleTile(k, open) }
                }
                // No answer is not "nothing similar": the row says so and asks again (tvOS `similarFailed`).
                else if (similarFailed && series != null) Column(Modifier.tvEnters(fadeInAlpha).tvSection(a, "aehnliche").padding(top = TvTheme.railsSpacing - TvTheme.railsPadding)) {
                    TvRailsTitle(translated("Ähnliches"))
                    Box(Modifier.fillMaxWidth().height(TvTheme.posterHeight), contentAlignment = Alignment.Center) {
                        TvDisruption(app, similarCause, buttonModifier = Modifier.onFocusChanged { noticeFocused = it.isFocused }, top = 0.dp, retry = { run.launch { load() } })
                    }
                }
                if (extras.isNotEmpty()) TvStrip(translated("Extras"), Modifier.tvEnters(fadeInAlpha).tvSection(a, "extras")) {
                    items(extras, key = { it.rowKey }) { x -> TvTile(x.image, x.name, null, landscape = true) { app.play.value = PlayRequest(x.id, null) } }
                }
                // After the rows, as on tvOS (`SeriesView`: `WatchersStrip` after Extras).
                TvWatchedBy(watchers, Modifier.tvEnters(fadeInAlpha).tvSection(a, "gesehenvon"))
                Spacer(Modifier.height(40.dp))
        }
        message?.let { text ->
            TvHintStrip(text, Modifier.align(Alignment.TopCenter).padding(top = 74.dp)) { message = null }
        }
        if (descriptionOpen) TvDescriptionFull(name, series?.description.orEmpty()) { descriptionOpen = false }
    }
}

/**
 * An episode in the strip, shared by the series page and the player's episode layer (mirrors tvOS
 * `EpisodesStrip`). **Same catalog format as tvOS** (`headerLine`/`durationRow`): "the accent rule · Title",
 * below it the runtime and time left. **Watched shows as a checkmark in the picture, not as a
 * word**: picture dimmed, title quiet; a full bar plus a checkmark would be the same information
 * twice. `title`/`subline` stay unchanged for the phone; the raw parts come separately from
 * `Kern.episodes`.
 */
@Composable
fun TvEpisodesTile(f: Episode, modifier: Modifier = Modifier, lengthy: (() -> Unit)? = null, running: Boolean = false, perform: () -> Unit) {
    // The core's words, as the iPad's and Apple TV's row ("2. Folge 2", then "Noch 12 Min." or "52 Min.").
    val title = f.title.ifEmpty { f.name }
    val subline = f.subline?.ifEmpty { null }
    val recede by animateFloatAsState(if (f.missing) 0.55f else 1f, tvTween(TV_SELECT_MS), label = "fehlt")
    TvTile(f.image, title, subline, landscape = true, progress = if (f.watched) null else f.progress,
             mark = if (f.watched) "gesehen" else null, modifier = modifier.alpha(recede),
             missingNote = if (f.missing) translated("Nicht auf dem Server") else null, lengthy = lengthy,
             // Watched = the tick top right and a quiet title, **the picture is not darkened** (tvOS `EpisodesStrip`: `watched:` only sets the badge state).
             dimmed = f.missing, titleQuiet = f.watched || f.missing,
             // In the player the running episode carries "Läuft" on its picture (tvOS `EpisodesStrip(running:)`).
             leadingCorner = if (running) ({ TvRunningMark() }) else null, perform = perform)
}
