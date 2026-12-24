package de.paulherter.swiftly

import de.paulherter.swiftly.shared.Glyph
import de.paulherter.swiftly.shared.Symbol
import de.paulherter.swiftly.shared.Strength
import androidx.compose.animation.Crossfade
import androidx.compose.foundation.lazy.items
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import coil3.compose.SubcomposeAsyncImage
import de.paulherter.swiftly.shared.Motion
import de.paulherter.swiftly.shared.Theme
import de.paulherter.swiftly.shared.translated
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import de.paulherter.swiftly.rustcore.SeerrCast
import de.paulherter.swiftly.rustcore.SeerrTileCard
import de.paulherter.swiftly.rustcore.seerrCastPerson
import kotlinx.coroutines.launch
import kotlinx.coroutines.future.await
import kotlinx.coroutines.withContext
import org.json.JSONObject
import de.paulherter.swiftly.design.SwiftlyTokens
import de.paulherter.swiftly.design.parts.rememberHeroTop
import de.paulherter.swiftly.design.parts.swiftlyHeroParallax
import java.time.LocalDate
import java.time.format.DateTimeFormatter
import java.time.format.FormatStyle

/** Response of `Kern.person`; landscape images and titles are already settled there. */
data class PeopleState(val description: String?, val born: String?, val place: String?, val image: String?,
                         val banner: List<String>, val title: List<GridTile>, val tmdb: Int? = null,
                         /** The server did not answer the title list; not "no titles". */
                         val disrupted: Boolean = false,
                         /** Why, in the core's word ([failureWord]). */
                         val cause: String? = null)

/** The cast tile of a Seerr title as the person page's target: the core's one open-person intent (`seerrCastPerson`). */
internal fun seerrPersonTarget(cast: SeerrCast, origin: String?): Destination {
    val info = seerrCastPerson(cast)
    return Destination("tmdb:${info.tmdb}", info.name, "Person", info.role, origin, info.tmdb?.toInt(), info.imageUrl)
}

/** What a person page loads: a person of a Seerr title has no library entry, so the page is complete at once. */
internal suspend fun personLoad(app: SwiftlyApplication, target: Destination): PeopleState =
    if (target.tmdb != null) PeopleState(null, null, null, target.image, emptyList(), emptyList(), tmdb = target.tmdb)
    else coroutineScope {
        // The titles past the first sixty are read again too: one of them may have been watched.
        val later = launch { app.peopleLater[target.id]?.again() }
        personRead(withContext(Dispatchers.IO) { app.rk.person(target.id).await() }).also { later.join() }
    }

internal fun personRead(json: String): PeopleState = JSONObject(json).let { o ->
    PeopleState(o.fieldText("beschreibung"), o.fieldText("geboren"), o.fieldText("ort"), o.fieldText("bild"),
                  o.fieldTexts("banner"), o.fieldList("titel") { gridTileRead(it) },
                  if (o.isNull("tmdb")) null else o.getInt("tmdb"),
                  o.optBoolean("gestoert", false), o.fieldText("ausfall"))
}

/** "24. Juni 1962" in the device language: `Text(datum, format: .date(.long))`. */
private fun longDate(iso: String): String? =
    runCatching { LocalDate.parse(iso).format(DateTimeFormatter.ofLocalizedDate(FormatStyle.LONG)) }.getOrNull()

/**
 * Mirrors `PersonView` in `Sources/Shared/PersonView.swift`, narrow version.
 *
 * **Nothing jumps in later.** Image, name and role are there with the tap; birthday, place,
 * biography and titles fade in together once the server has answered. The two lines under the name
 * keep their place from the start; if they came later they pushed the name up. "Can be requested"
 * sits below once Seerr is connected, never above, or it would shift.
 */
@Composable
fun PersonPage(app: SwiftlyApplication, target: Destination, open: (Destination) -> Unit, back: () -> Unit) {
    var state by remember(target.id) { mutableStateOf(app.peopleCache[target.id]) }
    var attempt by remember(target.id) { mutableIntStateOf(0) }
    // **Without an answer, not placeholders forever**: the error was swallowed, the page stayed empty
    // and offered no "Erneut versuchen".
    var failed by remember(target.id) { mutableStateOf(false) }
    var cause by remember(target.id) { mutableStateOf<String?>(null) }
    WatchStateChange(app) { attempt++ }
    LaunchedEffect(target.id, attempt) {
        failed = false
        try {
            val new = personLoad(app, target)
            state = new
            app.peopleCache[target.id] = new
        } catch (e: CancellationException) { throw e } catch (e: Exception) { cause = failureWord(e); failed = true }
    }
    val s = state
    // The first answer ends after sixty titles; the row's end asks for the next sixty (`PersonView`, `titleVisible`).
    val later = remember(target.id) { personLater(app, target) }
    val titles = later.row(s?.title.orEmpty())
    // What the person did that is not on the server: the core's list (`SeerrListsScreen.person_credits`, already without
    // the titles the server has), arriving later under the own titles.
    var requestable by remember(target.id) { mutableStateOf<List<SeerrTileCard>?>(null) }
    val run = rememberCoroutineScope()
    val tmdb = s?.tmdb
    val seerrPresent = app.seerrConnected.value
    LaunchedEffect(tmdb, seerrPresent) {
        if (tmdb == null || !seerrPresent) return@LaunchedEffect
        requestable = try {
            withContext(Dispatchers.IO) { app.seerr.ready().lists().personCredits(tmdb.toLong()) }
        } catch (e: CancellationException) { throw e } catch (_: Exception) { emptyList() }
    }
    val seerrReady = requestable != null || !seerrPresent || (s != null && tmdb == null)
    val on by animateFloatAsState(if (s != null) 1f else 0f, Motion.reveal(), label = "person")

    // **The images do not change by themselves.** A loop every six seconds was the only thing that
    // moved on its own ("nothing moves decoratively"), and it ignored "reduce motion". It stays on
    // the first image.
    val banner = s?.banner.orEmpty()

    val scroll = rememberScrollState()
    val density = LocalDensity.current.density

    val heroTop = rememberHeroTop(scroll)
    val wide = LocalWide.current
    val heroHeight = if (wide) Theme.heroHeightWide else SwiftlyTokens.Size.personPhoto.dp
    Box(Modifier.fillMaxSize().background(Theme.reason)) {
        // The page is the header's haze source (`HeaderAndContent`): the detail header blurs what runs under it.
        HeaderAndContent(header = { DetailHeader(target.name, { detailStrength(scroll.value.toFloat(), density) }, back) }) { _ ->
        Column(Modifier.fillMaxSize().verticalScroll(scroll, flingBehavior = de.paulherter.swiftly.design.parts.rememberSwiftlyFling())) {
            // **Person B** (`PersonView.hero`): a large photo on top, the name on the picture bottom left. The portrait is the
            // picture; the banner of the person's titles is only the fallback when there is no portrait.
            Box(Modifier.fillMaxWidth().height(heroHeight)) {
                ServerPicture(model = s?.image ?: banner.firstOrNull(), contentDescription = null, contentScale = ContentScale.Crop,
                    alignment = Alignment.TopCenter, modifier = Modifier.fillMaxSize().swiftlyHeroParallax(heroHeight, heroTop))
                HeroRunOut(Modifier.align(Alignment.BottomStart))
                Column(Modifier.align(Alignment.BottomStart).fillMaxWidth().padding(horizontal = Theme.edgeSpacing)
                        .padding(bottom = SwiftlyTokens.Spacing.lg.dp),
                    verticalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.xs.dp)) {
                    Text(target.name, style = Theme.title, color = Theme.font, maxLines = 2, overflow = TextOverflow.Ellipsis)
                    // The two lines have their place from the start and only fade in, so they do not push the name up.
                    Column(Modifier.alpha(on)) {
                        val row = Theme.small
                        Text(s?.born?.let(::longDate)?.let { translated("Geboren %@", it) } ?: " ",
                             style = row, color = Theme.fontQuiet, maxLines = 2, overflow = TextOverflow.Ellipsis)
                        Text(s?.place ?: " ", style = row, color = Theme.fontQuiet, maxLines = 2, overflow = TextOverflow.Ellipsis)
                    }
                }
            }

            // The role comes with the tap and waits for nothing.
            val role = target.role
            val origin = target.origin
            if (!role.isNullOrEmpty() && origin != null) {
                Text(translated("%@ in %@", role, origin),
                     style = Theme.tile, color = Theme.fontQuiet, maxLines = 2,
                     modifier = Modifier.padding(horizontal = Theme.edgeSpacing).padding(top = SwiftlyTokens.Spacing.md.dp))
            }

            // The expandable text of the title pages, so the biography does not push the titles away before one wants it.
            s?.description?.let { text ->
                Box(Modifier.padding(horizontal = Theme.edgeSpacing)
                        .readColumn(wide).alpha(on)) { CollapsibleText(text) }
            }

            // While nothing is there, a placeholder row as on Home.
            if (s == null && failed) {
                DisturbHint(app.serverAddress(), cause, spacingTop = 26.dp, retry = { attempt++ })
            } else if (s == null) {
                RailsPlaceholder(landscape = false, Modifier.padding(top = Theme.railsSpacing))
            }
            if (s != null) {
                if (s.title.isNotEmpty()) {
                    Box(Modifier.alpha(on)) {
                        Segment(translated("Auf deinem Server"), Theme.tileSpacing) {
                            items(titles, key = { it.rowKey }) { k ->
                                // The page's scope: the question outlives the tile that asked it.
                                if (k.rowKey == titles.last().rowKey) LaunchedEffect(titles.size) { run.launch { later.next() } }
                                GridTileView(k, Modifier.width(Theme.tileWidth)) { open(Destination(k.id, k.title, k.type)) }
                            }
                        }
                    }
                }
                // Under the own server, so nothing shifts above it.
                requestable?.takeIf { it.isNotEmpty() }?.let { list ->
                    Segment(translated("Nicht auf deinem Server"), Theme.tileSpacing) {
                        tilesWithKey(list, { it.key }) { t ->
                            SeerrCardTile(t, Modifier.width(Theme.railsWidth(wide))) { run.launch { openSeerrCard(app, t, open) } }
                        }
                    }
                }
                // **Failed is not empty.** "Nothing else with ... on your server" is a statement about the
                // inventory; if the server did not answer, nobody checked it. The error notice replaces only this
                // section, since image, name and biography are there.
                if (s.disrupted && s.title.isEmpty()) {
                    DisturbHint(app.serverAddress(), s.cause, Modifier.alpha(on), spacingTop = 26.dp, retry = { attempt++ })
                } else if (s.title.isEmpty() && requestable.isNullOrEmpty() && seerrReady) {
                    Text(translated("Auf deinem Server gibt es sonst nichts mit %@.", target.name),
                         style = Theme.body, color = Theme.fontQuiet,
                         modifier = Modifier.padding(horizontal = Theme.edgeSpacing).padding(top = SwiftlyTokens.Spacing.xl.dp).alpha(on))
                }
            }
            Spacer(Modifier.navigationBarsPadding().height((SwiftlyTokens.Spacing.xl + SwiftlyTokens.Spacing.sm).dp))
        }
        }
    }
}
