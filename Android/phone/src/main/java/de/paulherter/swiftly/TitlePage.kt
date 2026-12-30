package de.paulherter.swiftly

import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import de.paulherter.swiftly.shared.Glyph
import de.paulherter.swiftly.shared.Symbol
import de.paulherter.swiftly.shared.Strength
import android.content.Intent
import android.net.Uri
import androidx.compose.animation.animateContentSize
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyItemScope
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.semantics.role
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.layout.layout
import androidx.compose.ui.graphics.drawscope.withTransform
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import de.paulherter.swiftly.shared.Theme
import androidx.compose.animation.core.Animatable
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.ui.draw.drawBehind
import de.paulherter.swiftly.shared.Motion
import de.paulherter.swiftly.design.smoothRoundedShape
import de.paulherter.swiftly.shared.translated
import de.paulherter.swiftly.rustcore.SeerrTileCard
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.async
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.future.await
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONObject
import java.util.Locale
import de.paulherter.swiftly.design.SwiftlyArrivesStill
import de.paulherter.swiftly.design.parts.SwiftlyBlurFill
import de.paulherter.swiftly.design.SwiftlyFadeLayer
import de.paulherter.swiftly.design.SwiftlyMotion
import de.paulherter.swiftly.design.motion
import de.paulherter.swiftly.design.parts.SwiftlyToast
import de.paulherter.swiftly.design.SwiftlyTokens
import androidx.compose.material3.LocalContentColor
import de.paulherter.swiftly.design.parts.LocalSwiftlyGlyphSize
import de.paulherter.swiftly.design.parts.SwiftlyBackButton
import de.paulherter.swiftly.design.parts.SwiftlyBadge
import de.paulherter.swiftly.design.parts.SwiftlyBadgeKind
import de.paulherter.swiftly.design.parts.SwiftlyButton
import de.paulherter.swiftly.design.parts.SwiftlyButtonLook
import de.paulherter.swiftly.design.parts.SwiftlyButtonMode
import de.paulherter.swiftly.design.parts.SwiftlyButtonStyle
import de.paulherter.swiftly.design.parts.SwiftlyChipTheme
import de.paulherter.swiftly.design.parts.SwiftlyFactRow
import de.paulherter.swiftly.design.parts.SwiftlyHeaderCompact
import de.paulherter.swiftly.design.parts.SwiftlyHeaderCompactLabel
import de.paulherter.swiftly.design.parts.SwiftlyHeaderGlass
import de.paulherter.swiftly.design.parts.SwiftlyHeaderSurface
import de.paulherter.swiftly.design.parts.SwiftlyPartsTheme
import de.paulherter.swiftly.design.parts.SwiftlyRailHeader
import de.paulherter.swiftly.design.parts.SwiftlyShareButton
import de.paulherter.swiftly.design.parts.SwiftlyTitleActionField
import de.paulherter.swiftly.design.parts.SwiftlyTitleActionRow
import de.paulherter.swiftly.design.parts.rememberHeroTop
import de.paulherter.swiftly.design.parts.rememberSwiftlyFling
import de.paulherter.swiftly.design.parts.rememberSwiftlyRubberBand
import de.paulherter.swiftly.design.parts.swiftlyHeroParallax
import de.paulherter.swiftly.design.parts.swiftlyRecedesForPlayer
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.waitForUpOrCancellation
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.pointerInput
import kotlinx.coroutines.withTimeoutOrNull

data class WithAct(val id: String, val name: String, val role: String?, val image: String?, val rowKey: String = id)
data class FileInfo(val container: String?, val video: String?, val audio: List<String>, val subtitle: String, val hasSubtitle: Boolean)
data class Extra(val id: String, val name: String, val image: String?, val runtime: String?, val rowKey: String = id)

/** Response of `Kern.title`; the lines are already formatted there. */
data class Title(
    val id: String, val name: String, val type: String, val secondaryLine: String,
    /** "2026 · 1 h 52 min" without genre, for the TV (`TvDetailHeader`). */
    val yearRuntime: String, val headerImage: String?,
    val rating: Double?, val sharing: String?,
    /** A playback plan exists; without it the buttons stay disabled. */
    val planPresent: Boolean, val lossless: Boolean, val method: String?,
    val resumeFrom: Double?, val resumeText: String?,
    val description: String?, val direction: List<String>, val actors: List<WithAct>,
    val remembered: Boolean, val watched: Boolean, val file: FileInfo?,
    /** TV only, see `Tile.backdrop`. */
    val backdrop: String? = null,
    /** "25 min left" under the main button, and the fraction for the bar below it. */
    val remainingTime: String? = null,
    val progress: Double? = null,
    /** Title logo if the server has one, see `TitleMark`. */
    val logo: String? = null,
    /** The versions to choose from when the play button is pressed (`MediaVersions.choices`); empty = no choice. */
    val versions: List<Version> = emptyList(),
    /** The core's page seed (stored copies, no server answer yet): the playback plan is unknown, not absent. */
    val seed: Boolean = false,
    /** The picture the list tile showed (its memory-cache key): the hero's placeholder until the sharp backdrop is there. */
    val tileImage: String? = null,
    /** The proof line's answer of an earlier visit (the core's `beleg`, seed only): `lossless`/`method` hold it and the chip shows from frame 1. */
    val proofStored: Boolean = false,
    /** The player top bar facts of this title (the core's `kopf`), handed to the play request. */
    val head: String? = null,
    /** The title's public page (TMDB, else IMDb) for the share button, from the core (`teilenLink`); `null` when the server knows neither id. */
    val shareLink: String? = null,
    /** The title's TMDB id (from the server's provider ids): what the Seerr screens ask for. */
    val tmdb: Long? = null,
    /** The BlurHash of the head picture (the core's `kopfbildUnschaerfe`): its stand-in, and the page's colour, in frame 1. */
    val headerBlur: String? = null,
) {
    /** The proof chip has an answer to show: the fresh plan's, or the stored one of an earlier visit. */
    val proofShown: Boolean get() = planPresent || proofStored
}

/** One version of a title: its source ID and the line shown in the choice ("Name · 1080p · HEVC · 18,6 GB"). */
data class Version(val id: String, val label: String, val isDefault: Boolean = false)

/**
 * **A tap on Play starts the default version at once** (the core's rule, `VersionOption::list`): a title with
 * several versions no longer asks in front of the start. The others are offered by a long press on Play
 * ([versionMenu]). A copy on the device plays as it is.
 */
internal fun playDefault(app: SwiftlyApplication, id: String, since: Double?, head: String? = null, beforePlay: () -> Unit = {}) {
    beforePlay()
    app.play.value = PlayRequest(id, since, head = head)
}

/** The versions a long press on Play offers: the title's own list when there are at least two and no copy is on the device. */
internal fun versionsOffered(t: Title?, onDevice: Boolean): List<Version> =
    if (onDevice) emptyList() else t?.versions.orEmpty().takeIf { it.size >= 2 }.orEmpty()

/**
 * **Long press on Play: a small menu with only the versions**, the default one checked (the core's list and its
 * `standard` mark). Null when there is nothing to choose (one version, or a copy on the device): the press then
 * does nothing, as on Apple.
 */
internal fun versionMenu(app: SwiftlyApplication, t: Title?, id: String, since: Double?, beforePlay: () -> Unit = {}): (() -> Unit)? {
    val versions = versionsOffered(t, onDevice = app.downloads.file(id) != null)
    if (versions.isEmpty()) return null
    return {
        app.sheet.value = SheetRequest(translated("Fassung wählen"), versions.map { Choice(it.id, it.label) },
            versions.firstOrNull { it.isDefault }?.id, longRows = true) { source ->
            beforePlay()
            app.play.value = PlayRequest(id, since, source, t?.head)
        }
    }
}

internal fun JSONObject.fieldText(inputField: String): String? = if (isNull(inputField)) null else getString(inputField)
internal fun JSONObject.fieldNumber(inputField: String): Double? = if (isNull(inputField)) null else getDouble(inputField)
internal fun JSONObject.fieldTexts(inputField: String): List<String> =
    optJSONArray(inputField)?.let { a -> (0 until a.length()).map { a.getString(it) } } ?: emptyList()
internal fun <T> JSONObject.fieldList(inputField: String, read: (JSONObject) -> T): List<T> =
    optJSONArray(inputField)?.let { a -> (0 until a.length()).map { read(a.getJSONObject(it)) } } ?: emptyList()

internal fun titleRead(json: String): Title = JSONObject(json).let { o ->
    Title(o.getString("id"), o.getString("name"), o.optString("typ"), o.optString("nebenzeile"),
          o.optString("jahrLaufzeit"), o.fieldText("kopfbild"),
          o.fieldNumber("bewertung"), o.fieldText("freigabe"),
          o.optBoolean("planDa"), o.optBoolean("lossless") || o.optJSONObject("beleg")?.optBoolean("lossless") == true,
          o.fieldText("methode") ?: o.optJSONObject("beleg")?.fieldText("methode"),
          o.fieldNumber("fortsetzenAb"), o.fieldText("fortsetzenText"),
          o.fieldText("beschreibung"), o.fieldTexts("regie"),
          o.fieldList("darsteller") { WithAct(it.getString("id"), it.getString("name"), it.fieldText("rolle"), it.fieldText("bild"), it.optString("row_key").ifEmpty { it.getString("id") }) },
          o.optBoolean("gemerkt"), o.optBoolean("gesehen"),
          o.optJSONObject("datei")?.let { d ->
              FileInfo(d.fieldText("container"), d.fieldText("video"), d.fieldTexts("ton"), d.optString("untertitel"), d.optBoolean("hatUntertitel"))
          }, if (o.has("kulisse")) o.fieldText("kulisse") else null,
          o.fieldText("restzeit"), o.fieldNumber("fortschritt"), o.fieldText("logo"),
          o.fieldList("fassungen") { Version(it.getString("id"), it.getString("label"), it.optBoolean("standard")) },
          o.optBoolean("vorab"), o.fieldText("kachelbild"), o.has("beleg"), o.optJSONObject("kopf")?.toString(), o.fieldText("teilenLink"),
          if (o.has("tmdb") && !o.isNull("tmdb")) o.getLong("tmdb") else null, o.fieldText("kopfbildUnschaerfe"))
}

/** Frame 1 of a title page: what the core stored of the title (list entry and an earlier visit), `null` when nothing. */
internal fun titleSeed(app: SwiftlyApplication, id: String): Title? =
    app.rk.titleSeed(id).takeIf { it.isNotEmpty() }?.let { runCatching { titleRead(it) }.getOrNull() }

/**
 * What the device knows of a finished download (iOS `DownloadItem.asItem`): the head of its page while the server says nothing, with
 * the place it was left at. So a loaded title keeps its page, and its play button, without the server.
 */
internal fun titleFromDownload(app: SwiftlyApplication, id: String): Title? {
    val p = app.downloads.entries.value.firstOrNull { it.id == id && it.state == "fertig" } ?: return null
    val since = p.resumeFrom
    return Title(p.id, p.title, "Movie", secondaryLine = "", yearRuntime = "",
        headerImage = app.downloads.imageFile(id).takeIf { it.exists() }?.let { "file://" + it.absolutePath },
        rating = null, sharing = null, planPresent = false, lossless = false, method = null,
        resumeFrom = since, resumeText = since?.let(::resumeWords), description = null, direction = emptyList(), actors = emptyList(),
        remembered = false, watched = p.watched, file = null, seed = true)
}

/** The resume button's time in the core's words ("1 Std. 12 Min.", `TitleText::time_text`). */
internal fun resumeWords(seconds: Double): String {
    val total = seconds.toLong()
    val hours = total / 3600
    val minutes = total % 3600 / 60
    return if (hours > 0) translated("%lld Std. %lld Min.", hours, minutes) else translated("%lld Min.", minutes)
}

/** The facade reports "not signed in" as an identifier because the wording lives in the app catalog. */
internal fun errorString(reason: String, server: String? = null) = when (reason) {
    "nichtAngemeldet" -> translated("Nicht angemeldet.")
    // The server did not answer the hand-over (the core's `handedOver`): its sentence, never the identifier.
    "nichtVerbunden" -> translated("Der Server hat nicht geantwortet.")
    "keinPlan" -> translated("Die Wiedergabe hat nicht geklappt. Von %@ kamen keine Daten zum Abspielen.",
        server ?: translated("dem Server"))
    else -> reason
}

/**
 * The sentence for a caught exception; never raw `e.message`.
 *
 * Without network, "No connection." comes first: curl then only reports that the name cannot be
 * resolved, which would turn into "no server at this address", wrong since the address is fine.
 * An exception from the core is exactly `java.lang.Exception` (swift-java `throwAsException`),
 * and its message was already built by the facade via `readableError`. Everything else arises in
 * Kotlin (network during download, a broken response) and gets a fixed sentence.
 */
internal fun errorString(context: android.content.Context, error: Throwable): String {
    val network = context.getSystemService(android.net.ConnectivityManager::class.java)
    val online = runCatching {
        network?.activeNetwork?.let { network.getNetworkCapabilities(it) }
            ?.hasCapability(android.net.NetworkCapabilities.NET_CAPABILITY_INTERNET) == true
    }.getOrDefault(true)
    if (!online) return translated("Keine Verbindung.")
    if (error.javaClass == Exception::class.java) error.message?.takeIf { it.isNotBlank() }?.let { return it }
    if (error is java.io.IOException) return translated("Der Server hat nicht geantwortet.")
    return translated("Fehlgeschlagen")
}

/**
 * Mirrors `ItemDetailView` in `Sources/Shared/BrowseViews.swift`, narrow version.
 *
 * No spinner, no error page, as on iOS: the page appears at once with what the tap brought along
 * and is completed quietly. The last state is remembered in the app so returning from a deeper
 * page does not rebuild it.
 */
@Composable
fun TitlePage(app: SwiftlyApplication, target: Destination, open: (Destination) -> Unit, back: () -> Unit) =
    // Nothing inside the page animates in: the colour, the logo and the rows appear in place, only pictures dissolve once.
    SwiftlyArrivesStill { TitlePageBody(app, target, open, back) }

@Composable
private fun TitlePageBody(app: SwiftlyApplication, target: Destination, open: (Destination) -> Unit, back: () -> Unit) {
    var title by remember(target.id) { mutableStateOf(app.titleCache[target.id] ?: titleSeed(app, target.id) ?: titleFromDownload(app, target.id)) }
    /** Play was pressed before any title was known (not even the seed): the press starts when the title arrives. */
    var queuedPress by remember(target.id) { mutableStateOf(false) }
    var similar by remember(target.id) { mutableStateOf<List<GridTile>>(emptyList()) }
    var extras by remember(target.id) { mutableStateOf<List<Extra>>(emptyList()) }
    var watchers by remember(target.id) { mutableStateOf<List<Watcher>>(emptyList()) }
    var similarDisturbed by remember(target.id) { mutableStateOf(false) }
    // Why each part did not answer, in the core's word ([failureWord]).
    var similarCause by remember(target.id) { mutableStateOf<String?>(null) }
    var titleCause by remember(target.id) { mutableStateOf<String?>(null) }
    var collections by remember(target.id) { mutableStateOf<List<CollectionRailsData>>(emptyList()) }
    /** Everything below the description has been answered, see `load`. */
    var bottomPresent by remember(target.id) { mutableStateOf(false) }
    /** The title itself did not arrive; otherwise the page would stay half empty forever with no hint. */
    var titleDisturbed by remember(target.id) { mutableStateOf(false) }
    var remembered by remember(target.id) { mutableStateOf(title?.remembered ?: false) }
    var watched by remember(target.id) { mutableStateOf(title?.watched ?: false) }
    var message by remember { mutableStateOf<String?>(null) }
    // The titles Seerr could fetch that the server lacks, appended to "Ähnliche Titel" (iOS `seerrSimilar`); movies only.
    val seerrOn = app.seerrConnected.value
    var seerrSimilar by remember(target.id) { mutableStateOf<List<SeerrTileCard>>(emptyList()) }
    LaunchedEffect(title?.tmdb, title?.type, seerrOn) {
        val tmdb = title?.tmdb
        if (!seerrOn || tmdb == null || title?.type != "Movie") { seerrSimilar = emptyList(); return@LaunchedEffect }
        seerrSimilar = try { withContext(Dispatchers.IO) { app.seerr.ready().lists().similar("movie", tmdb) } } catch (e: CancellationException) { throw e } catch (_: Exception) { emptyList() }
    }
    val section = rememberCoroutineScope()
    val context = LocalContext.current
    val jerk = rememberJerk()
    val presses = remember(target.id) { PressedMarks() }

    suspend fun refresh() {
        val begun = presses.loadBegins()
        try {
            val new = presses.over(titleRead(withContext(Dispatchers.IO) { app.rk.title(target.id).await() }), begun)
            title = new
            app.titleCache[target.id] = new
            remembered = new.remembered
            watched = new.watched
            titleCause = null
        } catch (e: CancellationException) { throw e } catch (_: Exception) {}
    }

    suspend fun fieldFetch(): TitleField = try {
        TitleField.read(JSONObject(withContext(Dispatchers.IO) { app.rk.titleField(target.id).await() }))
    } catch (e: CancellationException) { throw e } catch (e: Exception) { TitleField.failed(e) }

    fun fieldAccept(field: TitleField) {
        field.similar?.let { similar = it }
        field.extras?.let { extras = it }
        similarCause = field.cause
        similarDisturbed = field.similar == null && similar.isEmpty()
    }

    /**
     * Everything below the description arrives at once (mirrors `ItemDetailView.bottomPresent` on iOS).
     * Cast, extras, collection and similar titles used to arrive one by one, squeeze into the page
     * and push the rest down. Now the page waits for all requests and shows them together with the
     * evidence line: no placeholders and no empty hint while loading is still in progress.
     */
    suspend fun load() {
        val begun = presses.loadBegins()
        coroutineScope {
            val a = async { try { titleRead(withContext(Dispatchers.IO) { app.rk.title(target.id).await() }) }
                            catch (e: CancellationException) { throw e } catch (e: Exception) { titleCause = failureWord(e); null } }
            val b = async { fieldFetch() }
            val c = async { collectionRailsLoad(app.rk, target.id) }
            val d = async { watchersLoad(app, target.id) }
            val read = a.await(); val surroundings = b.await(); val rails = c.await(); val seen = d.await()
            // From here on without interruption: everything lands in the same frame.
            val new = read?.let { presses.over(it, begun) }
            watchers = seen
            new?.let { title = it; app.titleCache[target.id] = it; remembered = it.remembered; watched = it.watched }
            if (queuedPress && new != null) { queuedPress = false; playDefault(app, target.id, new.resumeFrom, new.head) { jerk(Jerk.Medium) } }
            // A press must not start the film minutes later, when the page has asked again by itself.
            if (new == null) queuedPress = false else titleCause = null
            titleDisturbed = new == null && title == null
            fieldAccept(surroundings)
            collections = rails
            bottomPresent = true
        }
    }

    LaunchedEffect(target.id) { load() }
    // Everything, not only the part that says so: cast, extras, collections and watchers leave without a word (F-433).
    AsksWhenServerSilent(app, partsSilent(titleCause, similarCause)) { load() }

    // Reload after watching: progress, watched state and plan have changed.
    val playsNow = app.play.value != null
    var hasPlay by remember { mutableStateOf(false) }
    LaunchedEffect(playsNow) { if (playsNow) hasPlay = true else if (hasPlay) { hasPlay = false; refresh() } }
    // And once more when the end report is through; only then does the server know the position.
    // Also after a change to the watch state (tile menu), like `pagesRefresh` on iOS.
    val ended = app.playbackEnded.intValue + app.watchStateChanged.intValue
    val endedInitial = remember { ended }
    LaunchedEffect(ended) { if (ended != endedInitial) refresh() }

    /** Toggle first, then ask; if the server says no, revert and report, as on iOS. */
    fun toggle(mark: PageMark, an: Boolean, setDown: (Boolean) -> Unit, question: suspend (Boolean) -> String) {
        jerk(Jerk.Lightweight)
        setDown(an)
        val press = presses.pressed(mark, an)
        section.launch {
            val reason = withContext(Dispatchers.IO) { question(an) }
            val now = if (reason.isNotEmpty()) presses.refused(press) else presses.saved(press)
            setDown(now)
            if (reason.isNotEmpty()) message = errorString(reason)
            // Also after a refusal: a load that came in meanwhile stored the press.
            app.titleCache[target.id]?.let { app.titleCache[target.id] = it.marked(mark, now) }
        }
    }

    val scroll = rememberScrollState()
    val density = LocalDensity.current.density
    val t = title
    val name = t?.name ?: target.name
    val marked = watchlistMark(t != null, t?.seed == true, bottomPresent, remembered)

    // The colour of the header image under the page (`MoodReason`): at the content of the scroll
    // area, with transparent instead of solid surfaces above it (`LocalImageColor`).
    val mood = rememberImageAudio(t?.headerImage, t?.headerBlur)
    // At the top the page gives way under the finger, and the picture and the page's colour grow with it.
    val band = rememberSwiftlyRubberBand()
    val heroTop = rememberHeroTop(scroll, band)
    Box(Modifier.fillMaxSize().clipToBounds().background(Theme.reason)) {
        // The page is the header's haze source (`HeaderAndContent`): the detail header blurs what runs under it.
        HeaderAndContent(header = { DetailHeader(name, { detailStrength(scroll.value.toFloat(), density) }, back, right = shareRight(name, t?.shareLink)) }) { _ ->
        CompositionLocalProvider(LocalImageColor provides true, LocalImageAudio provides mood.tones) {
        Column(Modifier.fillMaxSize().verticalScroll(scroll, band, flingBehavior = rememberSwiftlyFling())
            .moodReason(mood, Theme.heroHeightValue, heroTop)) {
            Box(Modifier.fillMaxWidth()) {
            // Only the content steps back under the player; the picture and the page's colour stay (iOS `RecedesForPlayer`).
            Hero(t?.headerImage, name, "", mood, tile = t?.tileImage, top = heroTop, blur = t?.headerBlur, part = HeroPart.Picture)
            Column(Modifier.fillMaxWidth().swiftlyRecedesForPlayer()) {
            Hero(null, name, t?.secondaryLine.orEmpty(), logo = if (app.settings.titleAsLogo) t?.logo else null, part = HeroPart.Title)

            val wide = LocalWide.current
            Column(Modifier.padding(horizontal = Theme.edgeSpacing).padding(top = 4.dp).titleColumn(wide),
                   verticalArrangement = Arrangement.spacedBy(Theme.blockGap)) {
                ProofRow(t)
                // Button and action row as one block: `actionGap` between them, `blockGap` to everything else.
                Column(Modifier.padding(bottom = 8.dp).titleActionBlock(wide), verticalArrangement = Arrangement.spacedBy(Theme.actionGap)) {
                // Tap: the default version at once. Long press: only the versions (nothing with one version).
                PlayButtons(t, lengthy = versionMenu(app, t, target.id, t?.resumeFrom) { jerk(Jerk.Medium) }) { since ->
                    if (title == null) queuedPress = true else playDefault(app, target.id, since, title?.head) { jerk(Jerk.Medium) }
                }

                // The package's action row (`titleActionRow` on iOS): Merken, Gesehen, Laden, Mehr. The trailer lives in the Mehr menu.
                val seerrWords by produceState(SeerrMenuWords(), app.seerrAccess(), app.settings.coreSwitchesTaken()) { seerrMenuFollow(app) { value = it } }
                val download = if (app.settings.downloadButtonShow && t?.type != "Series") downloadActionField(app, target.id, name) else null
                TitleActionRow(listOfNotNull(
                    if (app.settings.watchlist) actionField(if (marked == true) Glyph.BookmarkFilled else Glyph.Bookmark, translated("Merkliste"),
                        translated(if (marked == true) "Gemerkt (Aktionszeile)" else "Merken (Aktionszeile)"), marked == true) { // caption keys of TitleActionRow.swift:35
                        watchlistPress(marked)?.let { want -> toggle(PageMark.Watchlist, want, { remembered = it }) { app.rk.remember(target.id, it).await() } }
                    } else null,
                    actionField(if (watched) Glyph.CheckmarkCircleFilled else Glyph.CheckmarkCircle, translated("Gesehen"), translated("Gesehen"), watched) {
                        toggle(PageMark.Watched, !watched, { watched = it }) { app.rk.watched(target.id, it).await() }
                    },
                    download,
                    actionField(Glyph.More, translated("Mehr"), translated("Mehr"), false) {
                        // The core's list (`DetailVm::more_menu`): "Abspielen auf ..." first, then the rest in the core's order.
                        val more = phoneMore(app, series = false, planKnown = t != null && t.planPresent,
                            begun = t?.resumeFrom != null, together = app.gemeinsam.value.mayCreate)
                        app.sheet.value = SheetRequest(name, more.choices + listOfNotNull(seerrWords.report?.let { Choice(MORE_REPORT, it) }, seerrWords.delete?.let { Choice(MORE_DELETE, it) }), null,
                                more.icons + (MORE_REPORT to Glyph.ReportBubble) + (MORE_DELETE to Glyph.Papierkorb),
                                cautionary = setOf(MORE_DELETE)) { choice ->
                            if (app.playOnChosen(choice, target.id, t?.resumeFrom ?: -1.0)) return@SheetRequest
                            if (choice == MORE_DELETE) {
                                section.launch { kotlinx.coroutines.delay(SheetSwitch)
                                    if (!deleteFlowOpen(app, target.id, back)) message = translated("Seerr kennt diesen Titel nicht.") }
                                return@SheetRequest
                            }
                            if (choice == MORE_REPORT) {
                                section.launch { kotlinx.coroutines.delay(SheetSwitch)
                                    if (!reportIssueOpen(app, target.id, null)) message = translated("Dieser Titel hat keine TMDB-Nummer.") }
                                return@SheetRequest
                            }
                            // The next sheet once this one is out; swapping in place jumped in height.
                            if (choice == "gemeinsam") { section.launch { kotlinx.coroutines.delay(SheetSwitch); sharedCreateOpen(app, target.id, name) }; return@SheetRequest }
                            section.launch {
                                when (choice) {
                                    "trailer" -> trailerStart(app, context, target.id)?.let { message = it }
                                    "vonvorn" -> playDefault(app, target.id, null)
                                    "zuruecksetzen" -> {
                                        val reason = withContext(Dispatchers.IO) { app.rk.watched(target.id, false).await() }
                                        if (reason.isNotEmpty()) message = errorString(reason)
                                        else { message = translated("Der Fortschritt ist zurückgesetzt."); refresh() }
                                    }
                                    "metadaten" -> {
                                        val reason = withContext(Dispatchers.IO) { app.rk.metadataRefresh(target.id).await() }
                                        message = if (reason.isEmpty()) translated("Der Server liest die Metadaten neu ein.") else errorString(reason)
                                    }
                                }
                            }
                        }
                    },
                ))
                }
                // `description`: blurb, 8 below it "Director" in 12, 4 in between, two lines at most.
                // No text yet (a seed from a tile): the three-line slot stands until the title has answered.
                if (t?.description == null && (t == null || t.seed) && titleCause == null) DescriptionSlot()
                t?.description?.let { text ->
                    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                        CollapsibleText(text)
                        if (t.direction.isNotEmpty()) Row(horizontalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.xs.dp)) {
                            Text(translated("Regie"), style = Theme.footnote, color = Theme.fontQuiet)
                            Text(t.direction.joinToString(", "), style = Theme.footnote, color = Theme.font, maxLines = 2, overflow = TextOverflow.Ellipsis)
                        }
                    }
                }
            }

            // The cast row stands in frame 1 (from the seed, else placeholders of final size); only the rows below it come later.
            val cast = t?.actors.orEmpty()
            if (cast.isNotEmpty()) Segment(translated("Besetzung"), 14.dp) {
                // The core merges a person with two roles into one row and hands every row a unique `rowKey`.
                items(cast, key = { it.rowKey }) { p -> CastTile(p) { open(Destination(p.id, p.name, "Person", p.role, name)) } }
            } else if (!bottomPresent) CastSlot()
            if (!bottomPresent && watchersExpected(app)) WatchersSlot()
            // Everything below stands at once, together, when `load` is done (see there).
            if (bottomPresent) Column {
            WatchedBy(watchers)
            if (extras.isNotEmpty()) Segment(translated("Extras"), 12.dp) {
                items(extras, key = { it.rowKey }) { e -> ExtraTile(e) { jerk(Jerk.Medium); app.play.value = PlayRequest(e.id, null) } }
            }
            // Above "Similar titles": the collection is the closer relation. Only for titles that belong to one (`Sammlungsreihe`).
            CollectionRail(collections, open)
            if (similar.isNotEmpty() || seerrSimilar.isNotEmpty()) Segment(translated("Ähnliche Titel"), Theme.tileSpacing) {
                items(similar, key = { it.rowKey }) { k -> GridTileView(k, Modifier.width(Theme.railsWidth(wide))) { open(Destination(k.id, k.title, k.type)) } }
                // Own titles first, then the ones Seerr could fetch.
                items(seerrSimilar.eachOnce(), key = { it.key }) { k -> SeerrCardTile(k, Modifier.width(Theme.railsWidth(wide))) { section.launch { openSeerrCard(app, k, open) } } }
            } else if (similarDisturbed) {
                // Only this section did not answer; the server formula for it alone.
                Column(Modifier.padding(top = Theme.railsSpacing), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                    SwiftlyRailHeader(translated("Ähnliche Titel"), titleColor = Theme.font, linkColor = Theme.fontVeryQuiet, modifier = Modifier.padding(horizontal = Theme.edgeSpacing))
                    DisturbHint(app.serverAddress(), similarCause, spacingTop = 0.dp, retry = { section.launch { load() } })
                }
            }
            t?.file?.let { FileExcerpt(it) }
            }
            Spacer(Modifier.navigationBarsPadding().height(SwiftlyTokens.Spacing.headerTop.dp))
            }
            }
        }
        }
        // The title did not come at all: the server's page over everything but the way back (iOS `serverDived`).
        if (titleDisturbed && t == null) Box(Modifier.fillMaxSize().background(Theme.reason)) {
            PageDisruption(app, titleCause, retry = { titleDisturbed = false; section.launch { load() } })
        }
        }
        HintStrip(message, Modifier) { message = null }
    }
}

/**
 * The head picture: the sharp backdrop, and until it is there the picture the list tile showed (still in the picture
 * memory under the tile's address, drawn with the same `Crop`), so the page opens with a picture in frame 1.
 * [top] is the picture's top edge relative to the scroll area: with it the picture takes the part's stretch and parallax
 * (`swiftlyHeroParallax`, twin of `swiftlyHeroParallax` on iOS).
 */
@Composable
internal fun HeroPicture(image: String?, tile: String?, top: (() -> Float)?, blur: String? = null) {
    val context = LocalContext.current
    val size = heroPictureSize(context)
    val request = remember(image, tile, size) { heroPictureRequest(context, image ?: tile, tile, size) }
    val place = Modifier.fillMaxSize().then(if (top != null) Modifier.swiftlyHeroParallax(Theme.heroHeightValue, top) else Modifier)
    // Opened by the tile zoom: the tile's own picture (its snapshot) stands in until the head picture has loaded and decoded,
    // so the head is never empty while the card flies; the head picture is requested from the first frame (and before it, on the tap).
    Box(Modifier.fillMaxSize()) {
    val stand = de.paulherter.swiftly.design.parts.LocalSwiftlyZoomPicture.current
    // No picture, or one that cannot be loaded: the grey area surface stands in (the picture's placeholder), under the run-out gradient.
    // While the head has no address yet (a request without data counts as failed) the tile's picture stands in instead. A picture that
    // failed gets the surface in any case, under the tile's: a poster is upright and draws nothing in this head, which stayed empty.
    var failed by remember(request) { mutableStateOf(false) }
    val address = image != null || tile != null
    if (if (address) failed else stand == null) Box(place.background(Theme.area).testTag("hero-surface"))
    stand?.let { androidx.compose.foundation.Canvas(place) { it() } }
    // Without the tile's picture the BlurHash stands in (`Picture.blur`); a tile picture still in the memory lies over it.
    // Also while the head has no address yet: only a picture that failed leaves the surface.
    if (stand == null && !(address && failed)) rememberBlurPicture(blur)?.let { SwiftlyBlurFill(it, place, Alignment.TopCenter) }
    FadingPicture(request, onMissing = { failed = true },
        // A stand-in that does not match the head's shape (the tile's picture) is cut at its top, as on Apple.
        alignment = Alignment.TopCenter,
        modifier = place)
    }
}

/** The head picture's size in px: the screen's width by the head's height, the size the head's picture box measures. */
private fun heroPictureSize(context: android.content.Context): coil3.size.Size {
    val metrics = context.resources.displayMetrics
    return coil3.size.Size(metrics.widthPixels, (Theme.heroHeightValue.value * metrics.density).toInt())
}

/**
 * The one request for the head picture: the page's picture and a prefetch on the tap share its address, size and memory key.
 */
private fun heroPictureRequest(context: android.content.Context, data: String?, tile: String?, size: coil3.size.Size) =
    coil3.request.ImageRequest.Builder(context).data(data).size(size)
        .apply { if (tile != null) placeholderMemoryCacheKey(HeldPicture.memoryName(tile)) }.build()

/**
 * Starts loading the head picture of the title or series a tile opens, on the tap, before its page is composed: the picture
 * is then in the picture memory (or on its way) when the head asks for it in the zoom's first frame.
 */
internal fun prefetchHeroPicture(app: SwiftlyApplication, context: android.content.Context, target: Destination) {
    val address = when (KernRules.pageType(target.type)) {
        "Series", "Episode" -> (app.seriesCache[target.id] ?: seriesSeed(app, target.id))?.headerImage
        "Person", "Profil", "Merkliste", "Genre", "BoxSet", "Playlist" -> null
        else -> (app.titleCache[target.id] ?: titleSeed(app, target.id) ?: titleFromDownload(app, target.id))?.headerImage
    } ?: return
    coil3.SingletonImageLoader.get(context).enqueue(heroPictureRequest(context, address, null, heroPictureSize(context)))
}

/** What [Hero] draws: a page whose title moves without its picture lays the two over each other (`TitleHeroTop(part:)`). */
internal enum class HeroPart { Both, Picture, Title }

/** Mirrors `Heldbild` + `HeroRunOut`: 350 high, gradient [HeroRunOutHeight], title and subline at the bottom left. */
@Composable
internal fun Hero(image: String?, name: String, secondaryLine: String, mood: AvState? = null, logo: String? = null, tile: String? = null,
                  /** The picture's top relative to the scroll area (`rememberHeroTop`); without it the picture stands still. */
                  top: (() -> Float)? = null, blur: String? = null, part: HeroPart = HeroPart.Both) {
    if (LocalWide.current) { HeroWide(image, name, secondaryLine, logo, tile, top, blur, part); return }
    Box(Modifier.fillMaxWidth().height(Theme.heroHeightValue)) {
        if (part != HeroPart.Title) {
            HeroPicture(image, tile, top, blur)
            HeroRunOut(Modifier.align(Alignment.BottomStart), mood)
        }
        if (part != HeroPart.Picture) Column(Modifier.align(Alignment.BottomStart).padding(horizontal = Theme.edgeSpacing).padding(bottom = 16.dp),
               verticalArrangement = Arrangement.spacedBy(4.dp)) {
            // The title above a hero image is the page title: same level as "Settings". The letter-spacing
            // comes with the level.
            // At most three lines, as on iOS: a very long title otherwise pushed the subline out of the frame.
            // With "title as logo" (Settings, Appearance) the logo goes here once it is ready.
            TitleMark(name, logo, row = 28.dp) {
                Text(name, style = Theme.title, color = Theme.font, maxLines = 3, overflow = TextOverflow.Ellipsis)
            }
            // The subline keeps its space even while empty. The title appears at once (from the target), the
            // subline only after loading, and the column hangs from the bottom. If the line came in later,
            // the title moved up by one line height.
            Text(secondaryLine.ifEmpty { " " }, style = Theme.footnote, color = Theme.fontQuiet,
                 maxLines = 2, overflow = TextOverflow.Ellipsis)
        }
    }
}

/**
 * The wide title page's head (`TitleHeroTop` with `wide`): the picture stands at the right edge, a share of the page's width
 * from the window's shape, 16:9, and runs out into the page colour around its top right corner. The title block starts at the
 * picture's middle, in the text column.
 */
@Composable
private fun HeroWide(image: String?, name: String, secondaryLine: String, logo: String?, tile: String?, top: (() -> Float)?, blur: String?, part: HeroPart) {
    val config = androidx.compose.ui.platform.LocalConfiguration.current
    val share = if (config.screenHeightDp > config.screenWidthDp) de.paulherter.swiftly.design.SwiftlyTokens.Backdrop.titleImageSharePortrait
                else de.paulherter.swiftly.design.SwiftlyTokens.Backdrop.titleImageShare
    BoxWithConstraints(Modifier.fillMaxWidth()) {
        val pictureWidth = maxWidth * share
        val pictureHeight = pictureWidth * 9f / 16f
        if (part != HeroPart.Picture) Column(Modifier.fillMaxWidth()) {
            Spacer(Modifier.height(pictureHeight / 2))
            Column(Modifier.padding(horizontal = Theme.margin(true)).padding(bottom = SwiftlyTokens.Spacing.lg.dp).widthIn(max = 420.dp),
                   verticalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.xs.dp)) {
                TitleMark(name, logo, row = 28.dp) {
                    Text(name, style = Theme.title, color = Theme.font, maxLines = 3, overflow = TextOverflow.Ellipsis)
                }
                Text(secondaryLine.ifEmpty { " " }, style = Theme.footnote, color = Theme.fontQuiet, maxLines = 2, overflow = TextOverflow.Ellipsis)
            }
        }
        // The picture takes no room of its own: the head is as high as the text, the picture reaches down behind what follows.
        val pictureSize = with(androidx.compose.ui.platform.LocalDensity.current) { androidx.compose.ui.unit.IntSize(pictureWidth.roundToPx(), pictureHeight.roundToPx()) }
        if (part != HeroPart.Title) Box(Modifier.align(Alignment.TopEnd).layout { measurable, _ ->
            val placeable = measurable.measure(androidx.compose.ui.unit.Constraints.fixed(pictureSize.width, pictureSize.height))
            layout(0, 0) { placeable.place(-pictureSize.width, 0) }
        }) {
            // The picture stretches with a pull but keeps the content's speed: it runs out softly on its own.
            Box(Modifier.fillMaxSize().then(if (top != null) Modifier.swiftlyHeroParallax(pictureHeight, top, parallax = false) else Modifier).softCorner()) { HeroPicture(image, tile, null, blur) }
        }
    }
}

/** `HeroSoftEdge`: the picture's opacity falls off in quarter ellipses around its top right corner (smootherstep, fully drawn up to 0.4). */
private fun Modifier.softCorner(): Modifier = this
    .graphicsLayer { compositingStrategy = androidx.compose.ui.graphics.CompositingStrategy.Offscreen }
    .drawWithContent {
        drawContent()
        val steps = (0..16).map { i ->
            val t = i / 16f
            val smooth = t * t * t * (t * (t * 6f - 15f) + 10f)
            (0.4f + 0.6f * t) to Color.Black.copy(alpha = 1f - smooth)
        }
        val brush = Brush.radialGradient(colorStops = arrayOf(0f to Color.Black, *steps.toTypedArray()), center = Offset(size.width, 0f), radius = size.width)
        withTransform({ scale(1f, size.height / size.width, pivot = Offset(size.width, 0f)) }) {
            drawRect(brush, topLeft = Offset(-size.width, 0f), size = Size(size.width * 3f, size.width * 3f), blendMode = BlendMode.DstIn)
        }
    }

/** `HeroRunOut.height` (StylePlayer.swift): the run-out starts 110 dp into the 350 dp picture, measured against the iPhone title page. */
internal val HeroRunOutHeight = 240.dp

/** Mirrors `HeroRunOut`: [HeroRunOutHeight] high so the title is not blank on bright posters either. */
@Composable
internal fun HeroRunOut(modifier: Modifier = Modifier, mood: AvState? = null) {
    // With an image colour it does not end in `reason` but in the mesh below (`HeroRunOut(image:)`):
    // exactly the section that lies under the page at this point.
    Box(modifier.fillMaxWidth().height(HeroRunOutHeight)
        .background(Brush.verticalGradient(*HeroLevels.map { (status, a) -> status to Theme.reason.copy(alpha = a) }.toTypedArray()))
        .then(if (mood != null) Modifier.heroRunOutColor(mood, Theme.heroHeightValue, HeroRunOutHeight) else Modifier))
}

/**
 * Mirrors `ProofRow`: direct play or the reason, rating, certification. Minimum height 26 and
 * shown as a whole so the button below does not move.
 */
@Composable
private fun ProofRow(t: Title?) =
    ProofRow(t != null, t?.proofShown == true, t?.lossless == true, t?.method, t?.rating, t?.sharing, planPending = t?.seed == true)

@Composable
internal fun ProofRow(loaded: Boolean, planPresent: Boolean, lossless: Boolean, method: String?, rating: Double?, sharing: String?,
                        /** A free-form evidence text instead of the playback plan; on the Seerr page, the status. */
                        own: Triple<Glyph, String, Color>? = null,
                        /** The playback chip is still to come: its place is kept (an invisible badge of its size), so the chips next to it do not move. */
                        planPending: Boolean = false) {
    // `ProofRow` on iOS (StylePlayer.swift:912): the package's tinted badges, `Spacing.sm` apart: stars, age rating, and
    // "Umgewandelt" only when the server has to convert (the normal case, direct play, says nothing). A free proof
    // (`own`) is a quiet badge with its glyph.
    val quiet = SwiftlyTokens.Colors.textSecondary.color
    val glyphSize = SwiftlyPartsTheme.factsGlyph.dp
    Row(Modifier.heightIn(min = SwiftlyChipTheme.badgeCompactHeight.dp).alpha(if (loaded) 1f else 0f), verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.sm.dp)) {
        rating?.let { b ->
            SwiftlyBadge(SwiftlyBadgeKind.Tinted, de.paulherter.swiftly.rustcore.ratingText(b, de.paulherter.swiftly.shared.Texts.language), tint = quiet,
                icon = { Symbol(Glyph.StarFilled, glyphSize, color = LocalContentColor.current, strength = Strength.Semibold) })
        }
        KernRules.ageText(sharing)?.let { SwiftlyBadge(SwiftlyBadgeKind.Tinted, it, tint = quiet) }
        if (own != null) {
            val (symbolText, word, _) = own
            SwiftlyBadge(SwiftlyBadgeKind.Tinted, word, tint = quiet, icon = { Symbol(symbolText, glyphSize, color = LocalContentColor.current) })
        } else if (planPending && !planPresent) {
            SwiftlyBadge(SwiftlyBadgeKind.Tinted, translated("Umgewandelt"), Modifier.alpha(0f), tint = quiet)
        } else if (planPresent && !lossless) {
            SwiftlyBadge(SwiftlyBadgeKind.Tinted, translated("Umgewandelt"), tint = quiet)
        }
    }
}

/**
 * Mirrors `primaryButton`: one button, not two: "Resume from ..." or "Play". "From the start" is
 * in the More sheet; a second button below was redundant. The progress is the thin line inside the
 * button, the remaining time is only the accessibility value. Disabled without a plan.
 */
@Composable
private fun PlayButtons(t: Title?, lengthy: (() -> Unit)? = null, play: (Double?) -> Unit) {
    // Ready from frame 1: a seed has no plan yet (the player asks for it itself), a press before any title is held.
    val ready = t == null || t.seed || t.planPresent
    val since = t?.resumeText
    if (since != null) PlayButton(Glyph.Play, translated("Fortsetzen ab %@", since), ready, main = true, lengthy = lengthy,
        progress = t.progress, remaining = t.remainingTime) { play(t.resumeFrom) }
    // iOS draws the watched bar on the main button whenever the core has a progress (BrowseViews.swift:370), not only with a resume point.
    else PlayButton(Glyph.Play, translated("Abspielen"), ready, main = true, lengthy = lengthy, progress = t?.progress) { play(null) }
}

/** Mirrors `DescriptionSlot`: three lines of the description's height as quiet bars, while no text has arrived. */
@Composable
internal fun DescriptionSlot() {
    Box(Modifier.fillMaxWidth()) {
        Text(List(3) { "M" }.joinToString("\n"), style = Theme.body.copy(lineHeight = 21.sp), color = Color.Transparent)
        Column(Modifier.padding(top = SwiftlyTokens.Spacing.xs.dp), verticalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.sm.dp)) {
            repeat(3) { line ->
                Box(Modifier.fillMaxWidth().padding(end = if (line == 2) 120.dp else 0.dp).height(12.dp)
                    .clip(smoothRoundedShape(4.dp)).background(Theme.fontVeryQuiet.copy(alpha = SwiftlyChipTheme.tintFill)))
            }
        }
    }
}

/**
 * The package's button (`SwiftlyButton`): `Play` for the main one (white, play glyph, the remaining-time line inside), `Secondary`
 * for the second route. The accent carries state, not a button colour. A long press runs [lengthy] (the versions of
 * `PlayMenu` on iOS); a hold without one is swallowed, so releasing does not start playback.
 */
@Composable
internal fun PlayButton(symbol: Glyph, text: String, an: Boolean, main: Boolean,
                        /** Disabled on a sheet in `area` needs `erhoeht`; otherwise only a quiet text colour remains. */
                        lockedArea: Color = Theme.area,
                        /** Long press: the title's tile menu (`TileMenu.swift`, main button). */
                        lengthy: (() -> Unit)? = null,
                        /** Resume point 0..1 of the title: drawn as a thin line at the bottom edge inside the main button. */
                        progress: Double? = null,
                        /** Remaining time, spoken as the button's state (no longer shown as text under it). */
                        remaining: String? = null,
                        /** The button keeps its height and shows neither triangle nor words; [text] is only spoken. */
                        blank: Boolean = false, perform: () -> Unit) {
    val jerk = rememberJerk()
    val none: @Composable () -> Unit = {}
    val glyph: @Composable () -> Unit = {
        Symbol(symbol, LocalSwiftlyGlyphSize.current.dp, color = LocalContentColor.current, strength = if (main) Strength.Semibold else Strength.Medium)
    }
    val style = SwiftlyButtonStyle(if (main) SwiftlyButtonMode.Play else SwiftlyButtonMode.Secondary,
        // The play icon is the part's own (`SwiftlyPlayGlyph`: 17 tall as drawn), as iOS passes no glyph to `.play`.
        progress = progress?.toFloat(), glyph = if (blank) none else if (main && symbol != Glyph.Play) glyph else null,
        look = SwiftlyButtonLook(lockedFill = lockedArea))
    SwiftlyButton(if (blank) " " else text, style, perform,
        Modifier.fillMaxWidth().semantics { if (blank) contentDescription = text; remaining?.let { stateDescription = it } }
            .then(if (an) Modifier.holdFirst { jerk(Jerk.Medium); lengthy?.invoke() } else Modifier),
        glyph = if (main) null else glyph, enabled = an)
}

/**
 * A hold on the button (the system's long-press time) runs [action] and swallows the rest of the touch, so the button's own
 * click does not fire on release. Looks at the touch before the button does (initial pass).
 */
private fun Modifier.holdFirst(action: () -> Unit): Modifier = pointerInput(Unit) {
    awaitEachGesture {
        awaitFirstDown(requireUnconsumed = false, pass = PointerEventPass.Initial)
        var held = true
        withTimeoutOrNull(viewConfiguration.longPressTimeoutMillis) { waitForUpOrCancellation(PointerEventPass.Initial); held = false }
        if (held) {
            action()
            do {
                val event = awaitPointerEvent(PointerEventPass.Initial)
                event.changes.forEach { it.consume() }
            } while (event.changes.any { it.pressed })
        }
    }
}

/** One field of the action row (`titleActionRow` on iOS): a glyph over a word, accent while on. */
internal fun actionField(symbol: Glyph, title: String, caption: String, active: Boolean, perform: () -> Unit) =
    SwiftlyTitleActionField(
        glyph = { Symbol(symbol, LocalSwiftlyGlyphSize.current.dp, color = LocalContentColor.current) },
        title = title, caption = caption, selected = active, action = perform)

/** The action row of a film or series page: the package's `SwiftlyTitleActionRow`, icon columns of equal width. */
@Composable
internal fun TitleActionRow(fields: List<SwiftlyTitleActionField>) {
    SwiftlyTitleActionRow(fields, { on, open -> SwiftlyButtonStyle(SwiftlyButtonMode.IconColumn, tinted = on, open = open) })
}

/** The "Laden" field: the arrow, the ring while it runs, the tray in the accent once loaded (`DownloadGlyph`). */
@Composable
internal fun downloadActionField(app: SwiftlyApplication, id: String, title: String): SwiftlyTitleActionField {
    val p = app.downloads.entries(id)
    val jerk = rememberJerk()
    return SwiftlyTitleActionField(
        glyph = {
            when (p?.state) {
                null -> Symbol(Glyph.TrayArrowDown, LocalSwiftlyGlyphSize.current.dp, color = LocalContentColor.current)
                "fertig" -> Symbol(Glyph.TrayArrowDown, LocalSwiftlyGlyphSize.current.dp, color = Theme.accent)
                else -> DownloadRing(p, LocalSwiftlyGlyphSize.current.dp)
            }
        },
        title = translated("Laden"), caption = translated("Laden"), selected = p != null,
        action = { jerk(Jerk.Lightweight); app.downloads.paintTap(p) { app.downloadsCreate(listOf(id), title) } })
}

/**
 * Mirrors `CollapsibleText` (1.1): three lines, and "Mehr" / "Weniger" in accent below, shown only where the
 * text is actually cut. Before it was one line with a chevron on every text, however short.
 */
@Composable
internal fun CollapsibleText(text: String) {
    var opened by remember { mutableStateOf(false) }
    var cut by remember(text) { mutableStateOf(false) }
    // Over an image colour no surface (`Theme.PressText`): the press shows only in the text's opacity.
    val onImage = LocalImageColor.current
    Column(Modifier.fillMaxWidth().animateContentSize(Motion.leap()), verticalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.xs.dp)) {
        Text(text, style = Theme.body.copy(lineHeight = 21.sp), color = Theme.font,
             maxLines = if (opened) Int.MAX_VALUE else 3, overflow = TextOverflow.Ellipsis, modifier = Modifier.fillMaxWidth(),
             onTextLayout = { if (!opened) cut = it.hasVisualOverflow })
        if (cut || opened) {
            val toggle = { opened = !opened }
            Text(translated(if (opened) "Weniger" else "Mehr"), style = Theme.tile, color = Theme.accent,
                 modifier = Modifier.heightIn(min = 28.dp).then(if (onImage) Modifier.pressText(toggle) else Modifier.pressRow(toggle)))
        }
    }
}

/** Mirrors `RailSection`: `railsSpacing` on top, the package's rail header, 12 to the row. */
@Composable
internal fun Segment(title: String, spacing: Dp, content: LazyListScope.() -> Unit) {
    Column(Modifier.padding(top = Theme.railsSpacing), verticalArrangement = Arrangement.spacedBy(12.dp)) {
        SwiftlyRailHeader(title, titleColor = Theme.font, linkColor = Theme.fontQuiet, modifier = Modifier.padding(horizontal = Theme.edgeSpacing))
        LazyRow(flingBehavior = rememberSwiftlyFling(), contentPadding = PaddingValues(horizontal = Theme.edgeSpacing),
                horizontalArrangement = Arrangement.spacedBy(spacing), content = content)
    }
}

/**
 * Only for the Seerr (TMDB) rows, whose items carry no core `row_key`: `items` with a stable key even if an identifier
 * occurs twice (the repeat gets `#2`, `#3`). Every list from the core keys on `rowKey` instead (Werkzeuge/lint-list-keys.py).
 */
internal fun <T> LazyListScope.tilesWithKey(list: List<T>, identifier: (T) -> String,
                                                    content: @Composable LazyItemScope.(T) -> Unit) {
    val counted = HashMap<String, Int>()
    val key = list.map { e ->
        val k = identifier(e)
        val n = (counted[k] ?: 0) + 1
        counted[k] = n
        if (n == 1) k else "$k#$n"
    }
    items(list.size, key = { key[it] }) { content(list[it]) }
}

/** Mirrors `SwiftlyTile(person:name:role:)` (TileApp.swift): the round tile. Without an image the circle stays empty, it draws no icon there. */
@Composable
internal fun CastTile(p: WithAct, perform: () -> Unit = {}) {
    de.paulherter.swiftly.design.parts.SwiftlyTile(
        mode = de.paulherter.swiftly.design.parts.SwiftlyTileMode.Person,
        size = de.paulherter.swiftly.design.parts.SwiftlyTileSize.Phone,
        title = p.name, subtitle = p.role?.takeIf { it.isNotEmpty() }, look = rememberTileLook(), onClick = perform,
    ) { FadingPicture(p.image, Modifier.fillMaxSize()) }
}

/** Mirrors `CastSlot`: the cast row before the title has answered, circles of the final size and the room of name and role. */
@Composable
private fun CastSlot() = SlotRow(translated("Besetzung")) {
    repeat(6) {
        Column(Modifier.width(Theme.castWidth), horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.sm.dp)) {
            SlotCircle(Theme.castSize)
            Column {
                Text("\n", style = Theme.tile, maxLines = 2)
                Text(" ", style = Theme.small)
            }
        }
    }
}

/** Mirrors `WatchersSlot`: "Gesehen von" as three quiet circles while the viewers have not answered. */
@Composable
private fun WatchersSlot() = SlotRow(translated("Gesehen von")) { repeat(3) { SlotCircle(WatcherSize) } }

/** A row's heading over quiet shapes that do not scroll; nothing of it is read out. */
@Composable
private fun SlotRow(title: String, content: @Composable RowScope.() -> Unit) {
    Column(Modifier.padding(top = Theme.railsSpacing).clearAndSetSemantics {}, verticalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.md.dp)) {
        SwiftlyRailHeader(title, titleColor = Theme.font, linkColor = Theme.fontQuiet, modifier = Modifier.padding(horizontal = Theme.edgeSpacing))
        Row(Modifier.padding(horizontal = Theme.edgeSpacing).wrapContentWidth(Alignment.Start, unbounded = true),
            horizontalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.md.dp), content = content)
    }
}

@Composable
private fun SlotCircle(size: Dp) = Box(Modifier.size(size).clip(CircleShape).background(Theme.fontVeryQuiet.copy(alpha = SwiftlyChipTheme.tintFill)))

/**
 * Mirrors `ExtraEntry` (ExtraEntry.swift:24): the landscape tile part, 210 wide, the core tile's picture and second line (the
 * poster tile's: primary picture, year; no runtime), `fixedLines: false` so a missing second line leaves no gap.
 */
@Composable
internal fun ExtraTile(e: Extra, play: () -> Unit) {
    de.paulherter.swiftly.design.parts.SwiftlyTile(
        mode = de.paulherter.swiftly.design.parts.SwiftlyTileMode.Landscape,
        size = de.paulherter.swiftly.design.parts.SwiftlyTileSize.Phone,
        title = e.name, subtitle = e.runtime, width = 210f, fixedLines = false,
        look = rememberTileLook(), onClick = play,
    ) { TileCover(e.image, Glyph.Film) }
}

/** Mirrors `fileExcerpt`: container, video, up to two audio tracks, subtitles, as the package's fact rows between hairlines. */
@Composable
private fun FileExcerpt(d: FileInfo) {
    Column(Modifier.padding(horizontal = Theme.edgeSpacing).padding(top = Theme.railsSpacing)) {
        // iOS takes back the margin `GroupsTitle` brings: "Datei" sits at the same edge as its rows and as "Besetzung" below.
        SwiftlyRailHeader(translated("Datei"), titleColor = Theme.font, linkColor = Theme.fontQuiet, modifier = Modifier.padding(bottom = SwiftlyTokens.Spacing.sm.dp))
        val rows = buildList {
            d.container?.let { add(translated("Container") to it) }
            d.video?.let { add(translated("Video") to it) }
            // The second audio row does not repeat the label.
            d.audio.forEach { audio -> add(translated("Ton") to audio) }
            add(translated("Untertitel") to d.subtitle)
        }
        Box(Modifier.fillMaxWidth().height(1.dp).background(Theme.line))
        rows.forEach { (name, value) ->
            SwiftlyFactRow(name, value)
            Box(Modifier.fillMaxWidth().height(1.dp).background(Theme.line))
        }
    }
}

/** `DetailHeader.strength`: the small title comes in over a ramp of 40 once the large one has left (`since` 200). */
internal fun detailStrength(scrollPx: Float, density: Float): Float =
    ((scrollPx / density - (Theme.heroHeightValue.value - 150f)) / 40f).coerceIn(0f, 1f)

/**
 * Mirrors `DetailHeader` (StylePlayer.swift:467): the way back on its glass circle over the picture (`SwiftlyBackButton`, glass
 * surface), the small title centred in the bar once the large one has left (`SwiftlyHeaderCompactLabel`), and behind both the
 * same header glass as every other header (`SwiftlyHeaderGlass`, strength = the title's). The page is its haze source.
 */
@Composable
internal fun DetailHeader(title: String, strength: () -> Float, back: () -> Unit,
                        /** A button on the right, e.g. Edit or share; without it an empty 44 field keeps the title centred. */
                        right: (@Composable () -> Unit)? = null) {
    val bar = SwiftlyTokens.Size.controlHeight.dp
    val pushedTop = LocalPushedTop.current
    // Wide: the window's one row (way back, search, share, profile). The search field takes the middle, so no small title comes there.
    if (pushedTop != null) Box(Modifier.fillMaxWidth()) {
        SwiftlyHeaderGlass(strength = strength(), modifier = Modifier.matchParentSize())
        val veil = androidx.compose.runtime.remember(strength) { de.paulherter.swiftly.design.parts.SwiftlyGlassVeil(strength) }
        androidx.compose.runtime.CompositionLocalProvider(de.paulherter.swiftly.design.parts.LocalSwiftlyGlassVeil provides veil) {
            Box(Modifier.statusBarsPadding().padding(horizontal = Theme.edgeSpacing).padding(top = PadTopRowGap, bottom = SwiftlyTokens.Spacing.xs.dp)) {
                PageTop(pushedTop, back, right)
            }
        }
    }
    else Box(Modifier.fillMaxWidth()) {
        // Strength follows the title, read in the draw phase of the part (a lambda would recompose; the value is read here).
        SwiftlyHeaderGlass(strength = strength(), modifier = Modifier.matchParentSize())
        Box(Modifier.fillMaxWidth().statusBarsPadding().padding(bottom = SwiftlyTokens.Spacing.xs.dp)) {
            // The discs stand under the header veil: their glass takes its tone (content scrolling under them glowed through).
            val veil = androidx.compose.runtime.remember(strength) { de.paulherter.swiftly.design.parts.SwiftlyGlassVeil(strength) }
            androidx.compose.runtime.CompositionLocalProvider(de.paulherter.swiftly.design.parts.LocalSwiftlyGlassVeil provides veil) {
            Row(Modifier.fillMaxWidth()
                    // Both glass discs stand on the content's margin: the 44 targets reach 2 pt past it.
                    .padding(horizontal = Theme.edgeSpacing - (SwiftlyTokens.Size.controlHeight - SwiftlyTokens.Size.playerGlass).dp / 2),
                verticalAlignment = Alignment.CenterVertically) {
                PageBack(back, SwiftlyHeaderSurface.Glass)
                Spacer(Modifier.weight(1f))
                if (right != null) right() else Spacer(Modifier.size(bar))
            }
            }
            // Beside the discs, `sm` between (iOS: margin - 4 + 44 + 8).
            Box(Modifier.fillMaxWidth().height(bar).padding(horizontal = Theme.edgeSpacing + bar + SwiftlyTokens.Spacing.xs.dp)
                    .graphicsLayer { alpha = strength() }.clearAndSetSemantics {}, contentAlignment = Alignment.Center) {
                SwiftlyHeaderCompactLabel(SwiftlyHeaderCompact(title), enabled = false)
            }
        }
    }
}

/**
 * Mirrors `ShareTitleLink` (HomeView.swift): the header's right button on a film or series page, the back arrow's twin on the same
 * glass disc; it hands the title's public page (TMDB, else IMDb, from the core) to the system share sheet. No link, no button.
 */
internal fun shareRight(name: String, url: String?): (@Composable () -> Unit)? = url?.let { link ->
    {
        SwiftlyShareButton(link, name, glyph = { Symbol(Glyph.Share, LocalSwiftlyGlyphSize.current.dp, color = LocalContentColor.current, strength = Strength.Semibold) },
            label = translated("Teilen"), surface = SwiftlyHeaderSurface.Glass)
    }
}

/**
 * A short message that goes away by itself: the package's toast ([SwiftlyToast]), under the status bar as on iOS, faded in and out in
 * place. [text] `null` takes it away; [close] clears whatever holds the message.
 */
@Composable
internal fun HintStrip(text: String?, modifier: Modifier, close: () -> Unit) {
    val shown = remember { ShownHint() }
    shown.take(text)
    SwiftlyFadeLayer(text != null, modifier.statusBarsPadding(), motion(SwiftlyMotion.Role.Standard)) {
        // One toast per appearance: the same words again while the old ones still fade get their own time.
        key(shown.turn) { SwiftlyToast(shown.text, close = close) }
    }
}

/** The words a [HintStrip] keeps while it fades out, and which appearance they belong to. */
private class ShownHint {
    var text = ""; private set
    var turn = 0; private set
    private var open = false
    fun take(new: String?) {
        if (new != null) { if (!open) turn++; text = new }
        open = new != null
    }
}


