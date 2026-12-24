package de.paulherter.swiftly.tv

import androidx.compose.foundation.layout.height
import androidx.compose.ui.unit.Dp
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.ScrollState
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.animateScrollBy
import androidx.compose.foundation.gestures.scrollBy
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusDirection
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import de.paulherter.swiftly.ServerPicture
import de.paulherter.swiftly.ManagementEntry
import de.paulherter.swiftly.RequestsChanged
import de.paulherter.swiftly.SeerrBadgeMark
import de.paulherter.swiftly.Spinner
import de.paulherter.swiftly.ringDue
import de.paulherter.swiftly.SwiftlyApplication
import de.paulherter.swiftly.design.SwiftlyTokens
import de.paulherter.swiftly.design.smoothRoundedShape
import de.paulherter.swiftly.shared.motionReduced
import de.paulherter.swiftly.rustcore.HubSectionKind
import de.paulherter.swiftly.rustcore.ListLoad
import de.paulherter.swiftly.rustcore.ProfileEntry
import de.paulherter.swiftly.rustcore.RequestPill
import de.paulherter.swiftly.rustcore.SeerrRequestsInfo
import de.paulherter.swiftly.shared.Glyph
import de.paulherter.swiftly.shared.Symbol
import de.paulherter.swiftly.shared.Theme
import de.paulherter.swiftly.shared.translated
import de.paulherter.swiftly.tmdbImage
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/** The gap a list starts below, and the strip in which a scrolled row fades out under the tabs (tvOS `listFade`). */
private val listFade = tvDp(36f)

/** How a section of the hub shares the focus with the page: who starts, and where it returns when a request card closes. */
internal class TvHubFocus(
    /** One section alone has no tab row, so the section takes the first focus. */
    val takesFirst: Boolean,
    /** Sits on the row [returnTo], or on the first pill when that row is gone. */
    val returnFocus: FocusRequester,
    val returnTo: Long?,
    val openCard: (Long) -> Unit,
)

/**
 * **Profile > "Verwaltung" / "Meine Anfragen" on TV** (tvOS `TVManagementHub`): the core's sections are the tabs (one section
 * alone: no tab row), title and tabs stand still, the section's list scrolls under them. A request opens as a card over the page.
 */
@Composable
fun TvManagementPage(app: SwiftlyApplication, back: () -> Unit) {
    BackHandler(onBack = back)
    var entry by remember { mutableStateOf<ProfileEntry?>(ManagementEntry.last(app)) }
    LaunchedEffect(Unit) {
        // Follows the core, so the numbers on the tabs move with every verdict and withdrawal below them.
        ManagementEntry.follow(app) { fresh -> if (fresh != null) entry = fresh else if (entry == null) back() }
    }
    var selected by remember { mutableIntStateOf(0) }
    val sections = entry?.let { ManagementEntry.drawn(it) }.orEmpty()
    val section = sections.getOrNull(selected) ?: sections.firstOrNull()
    val tabs = sections.size > 1
    val first = firstFocus(ready = tabs)

    var card by remember { mutableStateOf<Long?>(null) }
    var returnTo by remember { mutableStateOf<Long?>(null) }
    val returnFocus = remember { FocusRequester() }
    TvFocusOn(card, returnFocus, on = card == null && returnTo != null)

    Box(Modifier.fillMaxSize().background(Theme.reason)) {
        // The page under an open card keeps its place in the list, but takes no focus.
        CompositionLocalProvider(LocalFocusLocked provides (card != null)) {
            Column(Modifier.fillMaxSize().padding(top = TvTheme.edgeTop)) {
                Text(entry?.title ?: translated("Verwaltung"), style = TvTheme.titleLarge, color = Theme.fontText,
                     modifier = Modifier.padding(horizontal = TvTheme.edgePage))
                if (tabs) Row(Modifier.padding(horizontal = TvTheme.edgePage).padding(top = tvDp(SwiftlyTokens.TV.Spacing.md)),
                              horizontalArrangement = Arrangement.spacedBy(tvDp(SwiftlyTokens.TV.Spacing.sm))) {
                    sections.forEachIndexed { n, s ->
                        TvHubPill(ManagementEntry.tabLabel(s), if (n == 0) Modifier.focusRequester(first) else Modifier, selected = s == section) { selected = n }
                    }
                }
                if (entry == null) Box(Modifier.fillMaxWidth().height(120.dp), contentAlignment = Alignment.Center) { Spinner(26.dp) }
                val hub = TvHubFocus(!tabs, returnFocus, returnTo) { returnTo = it; card = it }
                Box(Modifier.weight(1f).fillMaxWidth()) {
                    key(section?.kind) {
                        when (section?.kind) {
                            HubSectionKind.REQUESTS -> if (section.manage) TvAdminQueueContent(app, hub) else TvRequestsContent(app, hub)
                            HubSectionKind.ISSUES -> TvAdminIssuesContent(app, hub.takesFirst)
                            HubSectionKind.SERVER -> TvServerAdminContent(app, hub.takesFirst)
                            else -> {}
                        }
                    }
                }
            }
        }
        card?.let { id -> key(id) { TvRequestCard(app, id) { card = null } } }
    }
}

/** A section's content fades in once it is there (tvOS `arrives`, `Theme.reveal`), it does not jump in; until then the ring turns. */
@Composable
internal fun TvArrives(ready: Boolean, content: @Composable () -> Unit) {
    val alpha by rememberTvFadeIn(Unit, ready)
    Box(Modifier.fillMaxSize()) {
        Box(Modifier.fillMaxSize().tvInFade { alpha }) { content() }
        if (!ready && ringDue()) Box(Modifier.fillMaxWidth().height(120.dp), contentAlignment = Alignment.Center) { Spinner(26.dp) }
    }
}

/** Section "Anfragen" for an account that only reads its own: what it asked Seerr for. */
@Composable
private fun TvRequestsContent(app: SwiftlyApplication, hub: TvHubFocus) {
    var info by remember { mutableStateOf<SeerrRequestsInfo?>(null) }
    var settled by remember { mutableStateOf(false) }
    var attempt by remember { mutableIntStateOf(0) }
    LaunchedEffect(RequestsChanged.version.intValue, attempt) {
        // The list of the last visit is there at once (the core's stash); the live read below replaces it.
        val stored = try { withContext(Dispatchers.IO) { app.seerr.lists().restoreRequests() } } catch (e: CancellationException) { throw e } catch (_: Exception) { null }
        if (stored != null && info == null) info = stored
        val live = withContext(Dispatchers.IO) { try { app.seerr.ready().lists().loadRequests() } catch (e: CancellationException) { throw e } catch (_: Exception) { null } }
        info = live ?: info
        settled = true
    }
    val run = rememberCoroutineScope()
    val i = info
    TvArrives(settled || info != null) {
        when {
            i != null && (i.load == ListLoad.CONTENT || i.rows.isNotEmpty()) -> TvRequestList(i, withAsker = false, hub) { p ->
                run.launch { info = withContext(Dispatchers.IO) { app.seerr.lists().selectPill(p) } }
            }
            !settled -> {}
            i?.load == ListLoad.OFFLINE || i?.load == ListLoad.FAILED -> TvSeerrAway(app, hub.takesFirst) { attempt++ }
            else -> TvEmpty(translated("Noch nichts angefragt"), translated("Was du bei Seerr anfragst, steht hier mit seinem Stand."), Glyph.Tray)
        }
    }
}

/** Seerr did not answer: Seerr's own address, not the library server's. */
@Composable
internal fun TvSeerrAway(app: SwiftlyApplication, takesFirst: Boolean, retry: () -> Unit) {
    val first = firstFocus(ready = takesFirst)
    TvDisruption(app, cause = null, address = app.seerrAddress().orEmpty(), buttonModifier = Modifier.focusRequester(first), retry = retry)
}

/** The core's pills over the core's rows, for the own list and for the manager's queue. A row opens the request card. */
@Composable
internal fun TvRequestList(i: SeerrRequestsInfo, withAsker: Boolean, hub: TvHubFocus, pick: (RequestPill) -> Unit) {
    val first = firstFocus(ready = hub.takesFirst)
    val rowThere = i.rows.any { it.id == hub.returnTo }
    TvHubList {
        TvHubPills {
            i.pills.forEachIndexed { n, p ->
                val start = if (n > 0) Modifier else if (rowThere) Modifier.focusRequester(first) else Modifier.focusRequester(first).focusRequester(hub.returnFocus)
                TvHubPill(p.title + " " + p.count, start, selected = p.selected, small = true) { pick(p.pill) }
            }
        }
        i.rows.forEach { r ->
            key(r.id) {
                val meta = listOfNotNull(translated(if (r.art == "tv") "Serie" else "Film"), r.detail, if (withAsker) r.requestedBy else null)
                TvPosterRow(r.title, r.poster, meta.joinToString(" · "), r.badge.line, SeerrBadgeMark.color(r.badge.kind),
                            if (r.id == hub.returnTo) Modifier.focusRequester(hub.returnFocus) else Modifier) { hub.openCard(r.id) }
            }
        }
    }
}

// ------------------------------------------------------------------ the parts of the hub

/** Puts the focus on [target] once it stands, each time [key] changes while [on]. */
@Composable
internal fun TvFocusOn(key: Any?, target: FocusRequester, on: Boolean = true) {
    LaunchedEffect(key, on) {
        if (!on) return@LaunchedEffect
        repeat(2) { withFrameNanos { } }
        if (runCatching { target.requestFocus(); true }.getOrDefault(false)) return@LaunchedEffect
        delay(2 * TvTheme.focusDeadline)
        runCatching { target.requestFocus() }
    }
}

/**
 * The scrolling part of a section: it fades out in the strip under the tabs. **Down scrolls on when no further row can take the
 * focus**, so the lines at the end (a thread's messages, a notice) can be read with the remote. [reads]: a page of plain text, where
 * Up and Down only scroll until its end.
 */
@Composable
internal fun TvHubList(state: ScrollState = rememberScrollState(), reads: Boolean = false, content: @Composable ColumnScope.() -> Unit) {
    val run = rememberCoroutineScope()
    val focus = LocalFocusManager.current
    val calm = motionReduced()
    Column(Modifier.fillMaxSize().tvFadeUnderBar(listFade, listFade)
            .onPreviewKeyEvent { e ->
                val down = e.key == Key.DirectionDown
                if (e.type != KeyEventType.KeyDown || !(down || (reads && e.key == Key.DirectionUp))) return@onPreviewKeyEvent false
                if (reads && !down && !state.canScrollBackward) return@onPreviewKeyEvent false
                if (!reads && focus.moveFocus(FocusDirection.Down)) return@onPreviewKeyEvent true
                val step = state.viewportSize * 0.4f * (if (down) 1 else -1)
                run.launch { if (calm) state.scrollBy(step) else state.animateScrollBy(step) }
                true
            }
            .verticalScroll(state).padding(horizontal = TvTheme.edgePage).padding(top = listFade, bottom = tvDp(SwiftlyTokens.TV.Spacing.page)),
        verticalArrangement = Arrangement.spacedBy(tvDp(SwiftlyTokens.TV.Spacing.xs)), content = content)
}

@Composable
internal fun TvHubPills(content: @Composable RowScope.() -> Unit) =
    Row(Modifier.padding(bottom = tvDp(SwiftlyTokens.TV.Spacing.xs)), horizontalArrangement = Arrangement.spacedBy(tvDp(SwiftlyTokens.TV.Spacing.sm)), content = content)

/** A tab, a filter ([small]) or a verb of the hub (tvOS `HubTabStyle`): a capsule. **White means the focus, and only the focus**: the open tab rests on the grey of a chosen choice (F-233). */
@Composable
internal fun TvHubPill(text: String, modifier: Modifier = Modifier, selected: Boolean = false, small: Boolean = false,
                       focusChanged: (Boolean) -> Unit = {}, perform: () -> Unit) {
    val spacing = SwiftlyTokens.TV.Spacing
    FocusArea(modifier.semantics { this.selected = selected }, focusChanged = focusChanged, perform = perform) { focus ->
        val ground = when {
            focus -> SwiftlyTokens.Colors.stateFocusFill.color
            selected -> SwiftlyTokens.Colors.glassPlayerOpen.color
            else -> Theme.area
        }
        Text(text, style = TvTheme.body, color = tvRowInk(focus, Theme.fontText), maxLines = 1,
             modifier = Modifier.clip(CircleShape).background(ground)
                 .padding(horizontal = tvDp(if (small) spacing.md else spacing.lg), vertical = tvDp(if (small) spacing.xs else spacing.sm)))
    }
}

/** A row of the hub (tvOS `.tvRow`): no surface at rest, the white row of every list in focus, no growth (F-234). [content] gets the focus for its inks. */
@Composable
internal fun TvHubRow(modifier: Modifier = Modifier, focusChanged: (Boolean) -> Unit = {}, perform: () -> Unit, content: @Composable (Boolean) -> Unit) {
    FocusArea(modifier.fillMaxWidth(), magnifier = 1f, focusChanged = focusChanged, perform = perform) { focus ->
        Box(Modifier.fillMaxWidth().clip(smoothRoundedShape(TvTheme.corner)).background(tvRowSurface(focus))) { content(focus) }
    }
}

/** Poster, title, one quiet line and the state in its colour: a request (tvOS `TVRequestEntryView`) or a report (`IssueEntryView`). */
@Composable
internal fun TvPosterRow(title: String, poster: String?, meta: String, status: String, statusColor: Color, modifier: Modifier = Modifier,
                         gap: Dp = tvDp(SwiftlyTokens.TV.Spacing.md), lines: Dp = tvDp(SwiftlyTokens.TV.Spacing.xs), perform: () -> Unit) {
    TvHubRow(modifier, perform = perform) { focus ->
        Row(Modifier.fillMaxWidth().padding(tvDp(SwiftlyTokens.TV.Spacing.sm)), horizontalArrangement = Arrangement.spacedBy(gap)) {
            TvPoster(poster, Modifier.size(40.dp, 60.dp), tvRowInk(focus))
            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(lines)) {
                Text(title, style = TvTheme.rail, color = tvRowInk(focus, Theme.fontText), maxLines = 1, overflow = TextOverflow.Ellipsis)
                Text(meta, style = TvTheme.body, color = if (focus) tvRowQuiet(true) else Theme.fontVeryQuiet, maxLines = 1, overflow = TextOverflow.Ellipsis)
                Text(status, style = TvTheme.body, color = tvRowInk(focus, statusColor), maxLines = 2, overflow = TextOverflow.Ellipsis)
            }
        }
    }
}

/** A Seerr poster; the film strip stands while there is no picture. */
@Composable
internal fun TvPoster(poster: String?, modifier: Modifier, ink: Color = Theme.font) {
    Box(modifier.clip(smoothRoundedShape(TvTheme.cornerTile)).background(Theme.area), contentAlignment = Alignment.Center) {
        Symbol(Glyph.Film, 11.dp, color = ink)
        ServerPicture(model = tmdbImage(poster, 342), contentDescription = null, contentScale = ContentScale.Crop, modifier = Modifier.matchParentSize())
    }
}
