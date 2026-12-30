package de.paulherter.swiftly

import de.paulherter.swiftly.tv.tvFocusLight
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.Orientation
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.draggable
import androidx.compose.foundation.gestures.rememberDraggableState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.wrapContentHeight
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.type
import androidx.compose.ui.focus.focusProperties
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.TransformOrigin
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.compose.ui.zIndex
import de.paulherter.swiftly.design.LocalReduceMotion
import de.paulherter.swiftly.design.LocalSwiftlyHaptics
import de.paulherter.swiftly.design.SwiftlyFadeLayer
import de.paulherter.swiftly.design.SwiftlyHaptics
import de.paulherter.swiftly.design.SwiftlyMotion
import de.paulherter.swiftly.design.animateAlphaAsState
import de.paulherter.swiftly.design.motion
import de.paulherter.swiftly.design.parts.SwiftlyNoticeCard
import de.paulherter.swiftly.design.parts.SwiftlyNoticeMetric
import de.paulherter.swiftly.design.parts.SwiftlyScrollPhysics
import de.paulherter.swiftly.rustcore.HomeLibraryChoice
import de.paulherter.swiftly.rustcore.SeerrArrival
import de.paulherter.swiftly.rustcore.SeerrHomeInfo
import de.paulherter.swiftly.rustcore.SeerrHomeState
import de.paulherter.swiftly.rustcore.HomeForm
import de.paulherter.swiftly.rustcore.homeRowOrder
import de.paulherter.swiftly.rustcore.homeRowOrderWithLive
import de.paulherter.swiftly.rustcore.homeRowOrderCarried
import de.paulherter.swiftly.rustcore.homeRowOrderMoved
import de.paulherter.swiftly.rustcore.seerrHomeMemoryKey
import de.paulherter.swiftly.rustcore.seerrHomePending
import de.paulherter.swiftly.shared.Glyph
import de.paulherter.swiftly.shared.Strength
import de.paulherter.swiftly.design.SwiftlyTokens
import de.paulherter.swiftly.shared.Theme
import de.paulherter.swiftly.shared.Symbol
import de.paulherter.swiftly.design.smoothRoundedShape
import de.paulherter.swiftly.shared.translated
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONArray
import kotlin.math.abs
import kotlin.math.roundToInt

// ---------------------------------------------------------------------------------------------------------------------
// The Home order (`startReihenfolge`, per server). The core heals it and lists the two Seerr sections only while Seerr is
// connected (`homeRowOrder`); the page lays its rows out by that list, so a Seerr section stands where the user put it.
// ---------------------------------------------------------------------------------------------------------------------

object StartOrderStore { val version = mutableIntStateOf(0) }

private fun orderKey(app: SwiftlyApplication) = "startReihenfolge|" + app.settings.serverKey()

private fun startOrderStored(app: SwiftlyApplication): List<String> {
    StartOrderStore.version.intValue
    val raw = app.store.rememberValue(orderKey(app)) ?: return emptyList()
    val j = runCatching { JSONArray(raw) }.getOrNull() ?: return emptyList()
    return (0 until j.length()).mapNotNull { j.optString(it).takeIf { s -> s.isNotEmpty() } }
}

/** The effective combined order: fixed rows, chosen libraries and, with Seerr connected, `seerr:arrival` / `seerr:requests`. */
fun startOrderEffective(app: SwiftlyApplication, live: Boolean = false): List<String> {
    val e = app.settings
    // The one-time carry-over of the old fixed-row order (the core decides; a non-empty answer is stored once).
    val carried = homeRowOrderCarried(startOrderStored(app), e.startRails)
    if (carried.isNotEmpty()) app.store.remember(orderKey(app), JSONArray(carried).toString())
    // `live`: Live TV is on as a feature, so the core lists `live:now` ("Läuft gerade") behind Continue watching and Next episode until it is moved.
    return homeRowOrderWithLive(startOrderStored(app), e.newAccessDisconnected,
        e.startLibraries.map { HomeLibraryChoice(it.id, it.name, it.collection) }, app.seerrConnected.value,
        // The core decides which Seerr sections a device form shows: handhelds both, a TV none.
        if (app.isTv) HomeForm.TV else HomeForm.HANDHELD, live)
}

/** Moves one row (`step` places up or down) and stores the whole order. */
fun startOrderShift(app: SwiftlyApplication, id: String, step: Int, live: Boolean = false) {
    val now = startOrderEffective(app, live)
    val from = now.indexOf(id)
    if (from < 0) return
    val to = (from + step).coerceIn(0, now.lastIndex)
    if (to == from) return
    app.store.remember(orderKey(app), JSONArray(homeRowOrderMoved(now, from.toUInt(), to.toUInt())).toString())
    StartOrderStore.version.intValue++
}

const val SEERR_ARRIVAL_ROW = "seerr:arrival"
const val SEERR_REQUESTS_ROW = "seerr:requests"
/** `HomeRowOrder.live` on iOS: the Live TV row "Läuft gerade". */
const val LIVE_NOW_ROW = "live:now"
/** The core's offline row of the titles on this device ("Geladen"). */
const val DOWNLOADED_ROW = "downloaded"

/** One row of the Home page in the user's order. */
sealed interface HomeRowItem {
    data class RailRow(val index: Int, val rail: Rail) : HomeRowItem
    data class SeerrRow(val part: SeerrHomePart) : HomeRowItem
    /** "Läuft gerade" (Live TV), a row of the same list like any other (`OrderedRow.live` in iOS `HomeView`). */
    data object LiveRow : HomeRowItem
    /** The rare support hint, laid in by the page under "Weiterschauen"; never part of the core's order. */
    data object Hint : HomeRowItem
}

/**
 * The rows the page draws, in the core's order. Rails the server answered without a row id (genre rows) come last, as
 * before. A Seerr section is a row only when its switch is on and it has something to show (or holds its room).
 */
fun homeLayout(app: SwiftlyApplication, rails: List<Rail>, seerr: SeerrHomeFlow, live: Boolean = false): List<HomeRowItem> {
    val byId = rails.filter { it.id.isNotEmpty() }.associateBy { it.id }
    val out = ArrayList<HomeRowItem>()
    val used = HashSet<String>()
    val block = seerr.block()
    // Offline the core adds the titles on this device ("Geladen"); the configured order does not know that row, and it stands
    // first, above every ordered row (iOS `HomeView`: `downloadedRail` before `orderedRows`).
    byId[DOWNLOADED_ROW]?.let { if (it.tiles.isNotEmpty() && used.add(DOWNLOADED_ROW)) out.add(HomeRowItem.RailRow(0, it)) }
    for (id in startOrderEffective(app, live)) {
        when (id) {
            LIVE_NOW_ROW -> if (live && app.settings.startLive) out.add(HomeRowItem.LiveRow)
            SEERR_ARRIVAL_ROW -> if (seerrArrivalOn(app) && block?.let { arrivalHas(it) } == true) out.add(HomeRowItem.SeerrRow(SeerrHomePart.Arrival))
            SEERR_REQUESTS_ROW -> if (seerrRequestsOn(app) && block?.let { it.rail.isNotEmpty() } == true) out.add(HomeRowItem.SeerrRow(SeerrHomePart.Requests))
            else -> byId[id]?.let { if (used.add(id)) out.add(HomeRowItem.RailRow(0, it)) }
        }
    }
    rails.filter { it.id.isEmpty() || it.id !in used }.forEach { out.add(HomeRowItem.RailRow(0, it)) }
    var n = 0
    return out.map { if (it is HomeRowItem.RailRow) it.copy(index = n++) else it }
}

/** The "ist da" notices, or the manager's line "Wartet auf dich" (iOS `has` of `.arrival`). */
private fun arrivalHas(h: SeerrHomeInfo) = h.arrivals.isNotEmpty() || h.attention != null

// ---------------------------------------------------------------------------------------------------------------------
// The Seerr state of the Home page: the core's answer, the shape reserved before it, the stored X and open/closed state.
// ---------------------------------------------------------------------------------------------------------------------

class SeerrHomeFlow(private val app: SwiftlyApplication) {
    var info by mutableStateOf<SeerrHomeInfo?>(null)
        private set
    private var settled by mutableStateOf(false)
    /** The profile [info] was read for. After a switch the old block can still take a press. */
    private var owner = app.accountId()

    /** The stored values and the Seerr lists are those of the profile in front (F-405): only its own block may write there. */
    private fun inFront(who: String) = app.accountId() == who && app.settingsSync.isFront(who)

    private fun memoryKey() = "seerrHome-" + seerrHomeMemoryKey(app.settings.serverKey().ifEmpty { null })
    private fun remembered() = app.store.rememberValue(memoryKey()).orEmpty()

    /** What the page draws now: the answer, or before it the blank reserve of the last start's shape (same size as the real cards). */
    fun block(): SeerrHomeInfo? {
        if (!app.seerrConnected.value) return null
        info?.let { return it }
        if (settled) return null
        return seerrHomePending(remembered())
    }

    /** The first start of a profile waits for Seerr up to the core's budget, so the rows below do not shift (`holdsPage`).
     *  Not at a start that decides about the move to https: only Seerr waits for that. */
    fun holdsPage() = !app.seerrStart.used && (block()?.holdsPage ?: false)

    /**
     * Reads the block (the page's effects call this on every change of connection, switches or order). The read runs in the
     * flow's own scope, never inside the caller's effect: an effect whose key changes is cancelled, and a cancelled read
     * used to leave the block `Awaiting` for good (no Seerr call, page held, `StartLeer` 18.11.).
     */
    fun load() = runner.request()

    private val runner = CoalescedLoad(CoroutineScope(SupervisorJob() + Dispatchers.Main)) { read() }

    private suspend fun read() {
        if (!app.seerrConnected.value) {
            // Disconnected: what was there goes, and a later connection starts as a first read again.
            info = null; settled = false
            return
        }
        val who = app.accountId()
        val stored = app.seerr.lists()
        if (!settled) {
            withContext(Dispatchers.IO) { stored.beginHome(remembered()) }
            // What the last start showed is there at once (the core's stash, no call); the live read below replaces it.
            val stale = withContext(Dispatchers.IO) {
                try { stored.restoreHome(dismissedRead(app), seerrArrivalOn(app), seerrRequestsOn(app)) }
                catch (e: CancellationException) { throw e } catch (_: Exception) { null }
            }
            if (stale != null && !settled && info == null && inFront(who)) { info = stale; owner = who }
        }
        // The first request is below: with the session the start settles on.
        val lists = app.seerr.ready().lists()
        if (lists !== stored && !settled) withContext(Dispatchers.IO) { lists.beginHome(remembered()) }
        val loaded = coroutineScope {
            if (!settled) launch {
                val gate = withContext(Dispatchers.IO) { runCatching { lists.gateHome() }.getOrNull() }
                if (gate != null && !settled && info == null && gate.state == SeerrHomeState.PENDING && inFront(who)) { info = gate; owner = who }
            }
            withContext(Dispatchers.IO) {
                try {
                    lists.setArrivalsExpanded(app.store.rememberValue(expandedKey) == "1")
                    lists.loadHome(dismissedRead(app), seerrArrivalOn(app), seerrRequestsOn(app))
                } catch (e: CancellationException) { throw e } catch (_: Exception) { null }
            }
        }
        // Another profile came in front meanwhile: the answer is not theirs.
        if (!inFront(who)) return
        // A failed read ends the reserve, but a block already on the page stays (iOS `SeerrBridge+Home`: `info?.state != .shown`):
        // offline the page keeps what it showed and the server notice stands above it.
        if (loaded == null) { if (info?.state != SeerrHomeState.SHOWN) info = null; settled = true }
        else if (loaded.state == SeerrHomeState.HIDDEN) {
            // "Nothing to show" is an answer to remember too: without it the profile stays "first start" and every new flow
            // held the page again until Seerr answered (`SeerrHomeInfo.pending("")` holds, `pending("-")` does not).
            app.store.remember(memoryKey(), loaded.memory)
            info = null; settled = true
        } else {
            if (loaded.state != SeerrHomeState.PENDING) { app.store.remember(memoryKey(), loaded.memory); settled = true }
            info = loaded; owner = who
            store(loaded)
        }
        // Start stands: the first Seerr read of this start (account, own requests, admin queue, discover rails) fills the
        // core's stash in the background; the core runs it once at a time and the pages wait for it.
        val hub = app.seerr.hub()
        CoroutineScope(SupervisorJob() + Dispatchers.IO).launch { runCatching { hub.warmUp() } }
    }

    /** The X or a swipe on a card: hidden for good; the core closes the stack of fewer than two.
     *  A block whose profile is no longer in front does nothing: the ids would land in the next profile's list. */
    fun dismiss(requestId: Long) {
        if (!inFront(owner)) return
        val lists = app.seerr.lists()
        val ids = lists.dismissArrival(requestId)
        dismissedWrite(app, ids)
        val next = lists.home()
        // The next start reserves the room the block has now, not the one with the card gone.
        app.store.remember(memoryKey(), next.memory)
        info = next
        store(next)
    }

    fun setExpanded(on: Boolean) {
        if (!inFront(owner)) return
        val next = app.seerr.lists().setArrivalsExpanded(on)
        info = next
        store(next)
    }

    private fun store(h: SeerrHomeInfo) = app.store.remember(expandedKey, if (h.arrivalsExpanded) "1" else "0")
}

private const val expandedKey = "seerrArrivalsExpanded"

/** Which section of the core's Home block a row draws. */
enum class SeerrHomePart { Arrival, Requests }

// ---------------------------------------------------------------------------------------------------------------------
// Drawing
// ---------------------------------------------------------------------------------------------------------------------

/** One Seerr section of the phone Home. Before the answer the blank reserve holds the room (skeleton cards, nothing to touch). */
@Composable
fun SeerrHomePartView(app: SwiftlyApplication, flow: SeerrHomeFlow, part: SeerrHomePart, open: (Destination) -> Unit) {
    val h = flow.block() ?: return
    val pending = h.state == SeerrHomeState.PENDING
    val run = rememberCoroutineScope()
    when (part) {
        SeerrHomePart.Arrival -> if (h.arrivals.isNotEmpty() || h.attention != null) Column(
            Modifier, verticalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.md.dp)) {
            // Wide, the card ends with the second landscape tile of the row below (iOS `arrivalWidth`).
            if (h.arrivals.isNotEmpty()) Box(Modifier.padding(horizontal = Theme.margin(LocalWide.current)).widthIn(max = arrivalWidth(LocalWide.current))) {
                ArrivalStack(h.arrivals, h.arrivalsExpanded, pending, app.isTv,
                    play = { a -> arrivalPlay(app, a, open) },
                    openTitle = { a -> open(Destination(a.libraryId, a.title, if (a.art == "tv") "Series" else "Movie")) },
                    close = { a -> flow.dismiss(a.requestId) }, setExpanded = { flow.setExpanded(it) })
            }
            // The manager's line: what waits for a decision, leading to the administration page (iOS `AttentionLine`, drawn by hand there too).
            // The card is the group's own (it brings the page margin itself), so no margin of ours around it.
            h.attention?.let { a ->
                CardView {
                    // Height floor outside the padding, as iOS `.padding(.vertical, rowPadV).frame(minHeight: rowHeight)`
                    // (SeerrHomeBlock.swift:405-407): inside it the floor came on top of the padding (87 dp, iPhone 67).
                    Row(Modifier.fillMaxWidth().pressRow { ManagementEntry.openQueue(open) }
                            .heightIn(min = Theme.rowHeight)
                            .padding(horizontal = SwiftlyTokens.Spacing.lg.dp, vertical = Theme.rowPadV),
                        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.md.dp)) {
                        Box(Modifier.width(Theme.rowIconWidth), contentAlignment = Alignment.Center) { Symbol(Glyph.Clock, Theme.rowSymbolSize, color = Theme.font) }
                        Column(Modifier.weight(1f)) {
                            Text(a.title, style = Theme.body.copy(fontSize = Theme.rowTitleSize, fontWeight = androidx.compose.ui.text.font.FontWeight.Medium), color = Theme.font)
                            Text(a.detail, style = Theme.small, color = Theme.fontVeryQuiet)
                        }
                        SeerrCountMark(a.count.toInt())
                        Symbol(Glyph.AngleRight, 13.dp, color = Theme.font, strength = Strength.Semibold)
                    }
                }
            }
        }
        SeerrHomePart.Requests -> if (h.rail.isNotEmpty()) Column(Modifier.alpha(if (pending) 0f else 1f).then(if (pending) Modifier.eatTouches() else Modifier),
                verticalArrangement = Arrangement.spacedBy(12.dp)) {
            de.paulherter.swiftly.design.parts.SwiftlyRailHeader(h.railTitle, titleColor = Theme.font, linkColor = Theme.fontVeryQuiet,
                modifier = Modifier.padding(horizontal = Theme.margin(LocalWide.current)))  // iOS `RailTitle(name: info.railTitle)` (SeerrHomeBlock.swift:111)
            LazyRow(flingBehavior = de.paulherter.swiftly.design.parts.rememberSwiftlyFling(), contentPadding = PaddingValues(horizontal = Theme.margin(LocalWide.current)), horizontalArrangement = Arrangement.spacedBy(Theme.tileSpacing)) {
                items(h.rail.eachOnce(), key = { it.key }) { t -> SeerrCardTile(t, Modifier.width(Theme.railsWidth(LocalWide.current))) { run.launch { openSeerrCard(app, t, open) } } }
            }
        }
    }
}

private fun Modifier.eatTouches(): Modifier = pointerInput(Unit) {
    awaitEachGesture {
        while (true) { awaitPointerEvent().changes.forEach { it.consume() } }
    }
}

/** The arrival card's width: the whole row on the phone, two landscape tiles and their gap in the wide layout. */
internal fun arrivalWidth(wide: Boolean): androidx.compose.ui.unit.Dp =
    if (wide) homeTileSize(landscape = true, wide = true).width * 2 + Theme.tileSpacing else androidx.compose.ui.unit.Dp.Unspecified

/** The TV's card. The phone's card is the shared notice: as tall as its picture, or its three lines of text in a large type. */
private val tvCardHeight = 90.dp
private val cardGap = 8.dp
private val peek = 12.dp
private val closedRoom = 8.dp
private val footerRoom = 44.dp
private const val shownBehind = 2
/** `ArrivalStack.stagger`: 0.03 s from card to card, up to the fourth. */
private const val cardStagger = 30L
private const val staggered = 4
/** From this share of its way out a card counts as gone (`SwipeAwayCard.leaves`). */
private const val leaves = 0.7f

/**
 * **Several "ist da" notices as a stack** (like the notification stacks of the phone). State and order live in the core
 * (`ArrivalDeck`, `arrivalsExpanded`); this draws every card by its place in the core's order.
 *
 * Closed: the front card, up to two cards peek out below it and a small count sits in the front card; a tap opens the stack.
 * Open: every card in a list, "Weniger anzeigen" below closes it. All cards are the same views in both states, so opening
 * and closing is one spring. Phone: a card swipes away to either side (or the X) and the cards below close the gap;
 * TV: select expands, the X is focusable. Pending: the same shape as skeleton bars, nothing to touch, so nothing moves
 * when the real cards fade in.
 */
@Composable
fun ArrivalStack(arrivals: List<SeerrArrival>, expanded: Boolean, pending: Boolean, tv: Boolean,
                 play: (SeerrArrival) -> Unit, openTitle: (SeerrArrival) -> Unit, close: (SeerrArrival) -> Unit,
                 setExpanded: (Boolean) -> Unit) {
    val count = arrivals.size
    val stacked = count > 1
    val open = expanded && stacked
    val calm = LocalReduceMotion.current
    // Phone: the front card's own height, once it stands (a card without a poster is as low as its text); until then, and as skeleton, a card with a poster.
    var measured by remember { mutableStateOf<androidx.compose.ui.unit.Dp?>(null) }
    val density = androidx.compose.ui.platform.LocalDensity.current
    val cardHeight = if (tv) tvCardHeight else measured.takeIf { !pending } ?: run {
        val text = (SwiftlyTokens.TypeScale.labelNotice.lineHeight * 2 + SwiftlyTokens.TypeScale.captionSmall.lineHeight) *
            density.fontScale + SwiftlyTokens.Spacing.xs
        (maxOf(SwiftlyNoticeMetric.picture.height, text) + 2 * SwiftlyNoticeMetric.padding).dp
    }
    val spec = motion<androidx.compose.ui.unit.Dp>(SwiftlyMotion.Role.Emphasized)
    val snap = androidx.compose.animation.core.snap<androidx.compose.ui.unit.Dp>()
    // A newly measured height is no movement: room and places take it at once.
    val heightBefore = remember { arrayOf(cardHeight) }
    val resized = heightBefore[0] != cardHeight
    androidx.compose.runtime.SideEffect { heightBefore[0] = cardHeight }
    val total = if (open) cardHeight * count + cardGap * (count - 1) + footerRoom else cardHeight + (if (stacked) closedRoom else 0.dp)
    val room by animateDpAsState(total, if (pending || resized) snap else spec, label = "arrival-room")
    Box(Modifier.fillMaxWidth().height(room)) {
        arrivals.forEachIndexed { index, a ->
            androidx.compose.runtime.key(a.requestId) {
                // Each card follows the one above it by a breath; with Reduce Motion none moves, they only fade.
                val unfolded = heldBack(open, if (calm) 0L else cardStagger * minOf(index, staggered))
                val behind = if (open) 0 else minOf(index, shownBehind)
                val back = if (unfolded) 0 else minOf(index, shownBehind)
                val still = pending || calm
                val y by animateDpAsState(if (unfolded) (cardHeight + cardGap) * index else peek * back, if (still || resized) snap else spec, label = "arrival-y")
                val scale by animateFloatAsState(if (unfolded) 1f else 1f - 0.05f * back,
                    if (still) androidx.compose.animation.core.snap() else motion(SwiftlyMotion.Role.Emphasized), label = "arrival-scale")
                val fade by animateAlphaAsState(if (!unfolded && index > shownBehind) 0f else 1f, motion(SwiftlyMotion.Role.Emphasized), calm, label = "arrival-fade")
                val live = !pending && (open || index == 0)
                // Each card keeps its own height, whatever the room of the stack is.
                val tall = if (tv || pending) Modifier.height(cardHeight) else Modifier.wrapContentHeight(Alignment.Top, unbounded = true)
                    .onSizeChanged { if (index == 0) measured = with(density) { it.height.toDp() } }
                Box(Modifier.zIndex((count - index).toFloat()).fillMaxWidth().then(tall)
                    .graphicsLayer { translationY = y.toPx(); scaleX = scale; scaleY = scale; transformOrigin = TransformOrigin(0.5f, 1f); alpha = fade }) {
                    ArrivalCard(a, pending, tv, live, depth = behind, lifted = stacked && !open && index < shownBehind,
                        badge = if (stacked && !open && index == 0) count else null,
                        tap = { if (stacked && !open) setExpanded(true) else openTitle(a) },
                        play = { play(a) }, close = { close(a) })
                }
            }
        }
        SwiftlyFadeLayer(heldBack(open, if (calm) 0L else (SwiftlyTokens.Motion.pressRowsDelay.response * 1000).toLong()),
                         Modifier.align(Alignment.BottomCenter), motion(SwiftlyMotion.Role.Emphasized)) { FooterButton(tv, Modifier) { if (open) setExpanded(false) } }
    }
}

/** [now], reached [wait] milliseconds later (`Animation.delay`); a turn in between starts the wait again from where it is. */
@Composable
private fun heldBack(now: Boolean, wait: Long): Boolean {
    var held by remember { mutableStateOf(now) }
    androidx.compose.runtime.LaunchedEffect(now, wait) { if (wait > 0) kotlinx.coroutines.delay(wait); held = now }
    return held
}

@Composable
private fun FooterButton(tv: Boolean, modifier: Modifier, perform: () -> Unit) {
    var focused by remember { mutableStateOf(false) }
    Box(modifier.height(footerRoom).onFocusChanged { focused = it.isFocused }.clickable(onClick = perform), contentAlignment = Alignment.Center) {
        if (tv) Text(translated("Weniger anzeigen"), style = Theme.small, color = Theme.fontQuiet,
             modifier = Modifier.clip(CircleShape).background(Theme.area).tvFocusLight(focused, CircleShape)
                 .padding(horizontal = 14.dp, vertical = 7.dp))
        else Box(Modifier.height(32.dp).clip(CircleShape).background(Theme.groupsArea)
                .padding(horizontal = SwiftlyTokens.Spacing.md.dp), contentAlignment = Alignment.Center) {
            Text(translated("Weniger anzeigen"), style = Theme.small.copy(fontWeight = androidx.compose.ui.text.font.FontWeight.SemiBold), color = Theme.fontQuiet)
        }
    }
}

@Composable
private fun ArrivalCard(a: SeerrArrival, pending: Boolean, tv: Boolean, live: Boolean, depth: Int, lifted: Boolean, badge: Int?,
                        tap: () -> Unit, play: () -> Unit, close: () -> Unit) {
    val shape = smoothRoundedShape(if (tv) Theme.corner else Theme.cornerCard)
    val scope = rememberCoroutineScope()
    val travel = remember { Animatable(0f) }
    var width by remember { mutableIntStateOf(1) }
    val edge = with(androidx.compose.ui.platform.LocalDensity.current) { Theme.margin(LocalWide.current).toPx() }
    val haptics = LocalSwiftlyHaptics.current
    var focused by remember { mutableStateOf(false) }
    // TV: the card is a focus target that holds Abspielen and the X; Compose's D-pad search never steps from it into its own children, so the
    // order card -> Abspielen -> X (and back) is set by hand.
    val cardReq = remember { androidx.compose.ui.focus.FocusRequester() }
    val playReq = remember { androidx.compose.ui.focus.FocusRequester() }
    val closeReq = remember { androidx.compose.ui.focus.FocusRequester() }
    val content by animateFloatAsState(if (pending) 0f else 1f, tween(250), label = "arrival-content")
    val swipe = if (!tv && live) Modifier.draggable(rememberDraggableState { d -> scope.launch { travel.snapTo(travel.value + d) } }, Orientation.Horizontal,
        onDragStopped = { v ->
            // The card lies between two empty fields of the page's width: it comes to rest in the field its run-out reaches, home or outside.
            val field = width + 2 * edge
            val rest = travel.value + SwiftlyScrollPhysics.runOut(v)
            var gone = false
            travel.animateTo(if (abs(rest) <= field / 2) 0f else if (rest > 0f) field else -field, SwiftlyScrollPhysics.bounce(), v) {
                if (!gone && abs(value) > field * leaves) { gone = true; haptics.tap(SwiftlyHaptics.Weight.Light); close() }
            }
        }) else Modifier
    val lift = SwiftlyTokens.Shadows.small
    val fills = if (tv || pending) Modifier.fillMaxSize() else Modifier.fillMaxWidth()
    Box(fills.onSizeChanged { width = it.width.coerceAtLeast(1) }
        .offset { IntOffset(travel.value.roundToInt(), 0) }
        .then(swipe)
        // The shadow lets the card behind read as a sheet of its own (iOS `ArrivalBanner.lifted`).
        .then(if (lifted && !tv && !pending) Modifier.shadow((lift.blur / 2).dp, shape, clip = false,
            ambientColor = lift.colorToken.color, spotColor = lift.colorToken.color) else Modifier)
        .clip(shape).background(Theme.area)
        .background(Color.Black.copy(alpha = if (tv) 0.10f * depth else 0f))
        .border(1.dp, Color.White.copy(alpha = if (tv && depth > 0) 0.12f else 0f), shape)
        .tvFocusLight(focused && tv && live, shape)
        .then(if (tv && live) Modifier.onPreviewKeyEvent { e ->
            if (focused && e.type == androidx.compose.ui.input.key.KeyEventType.KeyDown && e.key == androidx.compose.ui.input.key.Key.DirectionRight) { playReq.requestFocus(); true } else false
        } else Modifier)
        .focusRequester(cardReq)
        .onFocusChanged { focused = it.isFocused }
        .then(if (live) Modifier.clickable(onClick = tap) else Modifier)
        .then(if (!live && !pending) Modifier.clearAndSetSemantics { } else Modifier)) {
        // Skeleton bars of the exact final shape; they stay until the card is opaque.
        Row(Modifier.matchParentSize().alpha(1f - content).padding(start = 12.dp, top = 12.dp, bottom = 12.dp), verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            Box(Modifier.size(40.dp, 60.dp).clip(smoothRoundedShape(6.dp)).background(Color.White.copy(alpha = 0.07f)))
            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Box(Modifier.width(150.dp).height(14.dp).clip(CircleShape).background(Color.White.copy(alpha = 0.07f)))
                Box(Modifier.width(84.dp).height(11.dp).clip(CircleShape).background(Color.White.copy(alpha = 0.07f)))
            }
            Box(Modifier.width(92.dp).height(30.dp).clip(CircleShape).background(Color.White.copy(alpha = 0.07f)))
            Box(Modifier.width(28.dp))
        }
        if (!tv) {
            // The shared notice card (iOS `ArrivalBanner`); behind the front card it lies a little darker, with a light edge.
            val poster = a.poster?.takeIf { it.isNotEmpty() }
            SwiftlyNoticeCard(a.line, translated("Abspielen"), { if (live) play() }, translated("Ausblenden"), { if (live) close() },
                closeGlyph = { Symbol(Glyph.Cross, 13.dp, color = Theme.fontVeryQuiet, strength = Strength.Semibold) },
                modifier = fills.alpha(content), caption = translated("Deine Anfrage"), badge = badge,
                picture = if (poster == null) null else { { FadingPicture(tmdbImage(poster, 185), contentDescription = null, modifier = Modifier.fillMaxSize().background(Theme.raised)) } },
                actionGlyph = AppLogin.glyph(Glyph.Play, 11f))
            val cover by animateFloatAsState(if (depth > 0) 1f else 0f, motion(SwiftlyMotion.Role.Emphasized), label = "arrival-cover")
            Box(Modifier.matchParentSize().stackEdge(depth, cover, shape))
        } else Row(Modifier.fillMaxSize().alpha(content).padding(start = 12.dp, top = 12.dp, bottom = 12.dp, end = 4.dp), verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            FadingPicture(tmdbImage(a.poster, 185), contentDescription = a.title,
                          modifier = Modifier.size(40.dp, 60.dp).clip(smoothRoundedShape(6.dp)).background(Theme.raised))
            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    Text(a.line, style = Theme.listTitle, color = Theme.font, maxLines = 2, modifier = Modifier.weight(1f, fill = false))
                    badge?.let { Text("$it", style = Theme.small, color = Theme.fontQuiet,
                        modifier = Modifier.clip(CircleShape).background(Color.White.copy(alpha = 0.10f)).padding(horizontal = 7.dp, vertical = 2.dp)) }
                }
                if (live) CardAction(translated("Abspielen"), play, Modifier.focusProperties { left = cardReq; right = closeReq }.focusRequester(playReq))
            }
            if (live) {
                // TV: the app's focus look (magnify + brighten, no ring), like the other small TV controls.
                de.paulherter.swiftly.tv.FocusArea(Modifier.size(44.dp).focusProperties { left = playReq }.focusRequester(closeReq), magnifier = de.paulherter.swiftly.tv.TvTheme.focusMagnifierSmall, perform = close) { focus ->
                    Box(Modifier.matchParentSize(), contentAlignment = Alignment.Center) {
                        Symbol(Glyph.Cross, 14.dp, color = if (focus) Theme.font else Theme.fontQuiet, strength = Strength.Semibold, description = translated("Ausblenden"))
                    }
                }
            }
        }
    }
}

/**
 * A card behind the front one shows its edge only, its poster would reach down into it as a coloured strip ([cover] 1 = hidden); darker by
 * a step for each place, with a light hairline so its edge reads on a dark page.
 */
private fun Modifier.stackEdge(depth: Int, cover: Float, shape: androidx.compose.ui.graphics.Shape): Modifier =
    background(Theme.reason.copy(alpha = cover), shape).background(Theme.groupsArea.copy(alpha = Theme.groupsArea.alpha * cover), shape).then(if (depth == 0) Modifier else Modifier.background(SwiftlyTokens.Colors.baseBlack.color.copy(alpha = SwiftlyTokens.State.stackStepDim * depth), shape)
        .border(1.dp, SwiftlyTokens.Colors.borderHairline.color, shape))

@Composable
private fun CardAction(text: String, perform: () -> Unit, modifier: Modifier = Modifier) {
    var focused by remember { mutableStateOf(false) }
    Text(text, style = Theme.body, color = Theme.accent,
         modifier = modifier.clip(CircleShape).onFocusChanged { focused = it.isFocused }
             .tvFocusLight(focused, CircleShape).clickable(onClick = perform).padding(horizontal = 8.dp, vertical = 3.dp))
}

/** One Seerr section of the TV Home: same cards and rows, drawn with the TV's focusable parts. */
@Composable
fun TvSeerrPartView(app: SwiftlyApplication, flow: SeerrHomeFlow, part: SeerrHomePart, open: (Destination) -> Unit) {
    val h = flow.block() ?: return
    val pending = h.state == SeerrHomeState.PENDING
    val run = rememberCoroutineScope()
    when (part) {
        SeerrHomePart.Arrival -> if (h.arrivals.isNotEmpty()) Box(Modifier.padding(horizontal = de.paulherter.swiftly.tv.TvTheme.edgePage, vertical = de.paulherter.swiftly.tv.TvTheme.railsPadding)) {
            ArrivalStack(h.arrivals, h.arrivalsExpanded, pending, true,
                play = { a -> arrivalPlay(app, a, open) },
                openTitle = { a -> open(Destination(a.libraryId, a.title, if (a.art == "tv") "Series" else "Movie")) },
                close = { a -> flow.dismiss(a.requestId) }, setExpanded = { flow.setExpanded(it) })
        }
        SeerrHomePart.Requests -> if (h.rail.isNotEmpty()) Column(Modifier.alpha(if (pending) 0f else 1f).then(if (pending) Modifier.eatTouches() else Modifier)) {
            de.paulherter.swiftly.tv.TvRailsTitle(h.railTitle)
            LazyRow(contentPadding = PaddingValues(horizontal = de.paulherter.swiftly.tv.TvTheme.edgePage, vertical = de.paulherter.swiftly.tv.TvTheme.railsPadding),
                    horizontalArrangement = Arrangement.spacedBy(de.paulherter.swiftly.tv.TvTheme.tileSpacing)) {
                items(h.rail.eachOnce(), key = { it.key }) { t ->
                    de.paulherter.swiftly.tv.TvTile(tmdbImage(t.poster, 342), t.title, t.badge?.line) { run.launch { openSeerrCard(app, t, open) } }
                }
            }
        }
    }
}
