package de.paulherter.swiftly

import kotlinx.coroutines.delay
import androidx.compose.runtime.CompositionLocalProvider
import de.paulherter.swiftly.design.parts.SwiftlyMenuPresenter
import de.paulherter.swiftly.design.parts.SwiftlyMenuNavigator
import de.paulherter.swiftly.design.parts.SwiftlyMenuMetric
import de.paulherter.swiftly.design.parts.SwiftlyMenuLevelView
import de.paulherter.swiftly.design.parts.SwiftlyMenuAction
import de.paulherter.swiftly.design.parts.LocalSwiftlyMenuLook
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.zIndex
import de.paulherter.swiftly.rustcore.PlayerMenuAction
import de.paulherter.swiftly.rustcore.PlayerMenuDeviceRow
import de.paulherter.swiftly.rustcore.PlayerMenuHandoffState
import de.paulherter.swiftly.rustcore.PlayerMenuLevel
import de.paulherter.swiftly.rustcore.PlayerMenuTrackTab
import de.paulherter.swiftly.rustcore.PlayerMenuWords
import de.paulherter.swiftly.rustcore.PlayerMenus
import de.paulherter.swiftly.shared.Theme
import de.paulherter.swiftly.shared.translated
import kotlinx.coroutines.launch

// **The player's menus on the phone**: their session, and what the core's pages say as plain data.
// The core builds every level (`playerMenusFor`, the same `build_menus` as `PlayerVm::menus`): which rows exist, their
// order, their words, what a press does. This file owns no list of options; it turns a core page into a `LevelSpec`
// (`PlayerMenuSpecs`); `PlayerSheets.kt` and the season box below draw it with the design parts. Mirrors `Sources/Shared/PlayerMenuSession.swift`, `MenuBox.swift`, `MenuRows.swift`.

/** `Folgen` is the episodes (or chapters) panel of the TV player: no core level, the host draws its content. */
internal enum class MenuKind { Tracks, Settings, Seasons, Handoff, Folgen }

/** Which menu is mounted and whether it is open. Closing keeps it mounted for the close motion. */
internal class PlayerMenuSession {
    var kind by mutableStateOf<MenuKind?>(null); private set
    var isOpen by mutableStateOf(false); private set
    var stack by mutableStateOf<List<PlayerMenuLevel>>(emptyList()); private set
    var tab by mutableStateOf(PlayerMenuTrackTab.SUBTITLES)
    var handoffBusy by mutableStateOf<String?>(null)
    /** The chosen audio and subtitle id the menu shows as selected (the engine has no observable state for it). */
    var audioSelected by mutableIntStateOf(-1)
    var subtitleSelected by mutableIntStateOf(-1)
    /** Has the player reported its tracks yet? Until then the track menu says they are loading; after that it never does. */
    var tracksArrived: () -> Boolean = { false }
    /** Is the picture there? The tracks come with it: a list still empty soon after is a film without sound. */
    var pictureShown: () -> Boolean = { false }
    /** Each opening button's frame in the window (only a box hangs from one: the season list). */
    val anchors = mutableStateMapOf<MenuKind, Rect>()
    /** Android TV: an inner step of the open sheet that Back answers first (the settings sheet's choices return to their row). */
    var innerBack: (() -> Boolean)? = null
    /** Android TV: the tool of "Untertitel & Ton" whose page is open (0 Zeit anpassen, 1 Aussehen, 2 Untertitel suchen); back on
     *  the sheet, the focus returns to it (a closed page hands the focus back to its trigger). */
    var tvTool: Int = -1

    fun root(k: MenuKind): PlayerMenuLevel? = when (k) {
        MenuKind.Tracks -> PlayerMenuLevel.Tracks(PlayerMenuTrackTab.SUBTITLES)
        MenuKind.Settings -> PlayerMenuLevel.Options
        MenuKind.Seasons -> PlayerMenuLevel.Seasons
        MenuKind.Handoff -> PlayerMenuLevel.Handoff
        MenuKind.Folgen -> null
    }

    /** Another button while a box is open moves the box to it (one tap, no close first); the same button closes. */
    fun open(k: MenuKind) {
        if (isOpen && kind == k) { close(); return }
        if (kind != k) { stack = listOfNotNull(root(k)); tab = PlayerMenuTrackTab.SUBTITLES }
        kind = k
        isOpen = true
    }
    fun close() { isOpen = false }
    fun finished() { if (!isOpen) { kind = null; stack = emptyList() } }
    fun push(level: PlayerMenuLevel) {
        if (level is PlayerMenuLevel.Tracks) tab = level.tab
        if (level is PlayerMenuLevel.TimeAdjust) tab = level.tab
        stack = stack + level
    }
    fun back() { if (stack.size > 1) stack = stack.dropLast(1) }
}

// MARK: Plain data of a level (what the box draws)

internal data class MenuCapsule(val id: String, val label: String)

internal sealed class RowSpec {
    data class Value(val id: String, val label: String, val value: String?) : RowSpec()
    data class Check(val id: String, val label: String, val detail: String?, val selected: Boolean) : RowSpec()
    data class Toggle(val id: String, val label: String, val on: Boolean) : RowSpec()
    data class Capsules(val id: String, val caption: String, val items: List<MenuCapsule>, val selected: String?, val compact: Boolean = false) : RowSpec()
    data class Device(val id: String, val name: String, val kind: String, val loading: Boolean, val enabled: Boolean) : RowSpec()
    data class Person(val name: String, val status: String) : RowSpec()
    data class Action(val id: String, val label: String, val destructive: Boolean, val symbol: String? = null) : RowSpec()
    data class Section(val text: String) : RowSpec()
    data class Hint(val text: String) : RowSpec()
    /** "noch 14 Min.": the core's deadline (unix ms) shown against the clock; display only. */
    data class SleepLeft(val deadlineMs: Long) : RowSpec()
    object Divider : RowSpec()
}

internal data class StepSpec(val value: String, val caption: String, val earlier: String, val later: String, val reset: String, val canReset: Boolean)
internal data class FooterSpec(val id: String, val label: String, val quiet: Boolean)

internal data class LevelSpec(
    val backTitle: String? = null,
    val segments: List<MenuCapsule> = emptyList(),
    val segmentSelected: String? = null,
    val search: Boolean = false,
    val rows: List<RowSpec> = emptyList(),
    val step: StepSpec? = null,
    val fixedRows: List<RowSpec> = emptyList(),
    val footer: List<FooterSpec> = emptyList(),
)

internal class Built(val spec: LevelSpec, val actions: Map<String, PlayerMenuAction>)

internal fun PlayerMenuWords.text(): String = when (this) {
    is PlayerMenuWords.Key -> translated(key)
    is PlayerMenuWords.Count -> translated(key, count.toInt())
    is PlayerMenuWords.Pair -> translated(first) + " · " + translated(second)
    is PlayerMenuWords.Literal -> text
}

/** Turns the core's pages into level data. Decides nothing: order, words and selection come from the core. */
internal class PlayerMenuSpecs(private val menus: PlayerMenus, private val tab: PlayerMenuTrackTab, private val handoffBusy: String?,
                               private val canReport: Boolean, private val canLock: Boolean,
                               private val sleepDeadlineMs: Long? = null, private val tracksArrived: Boolean = false,
                               /** The sheet around the first page has its own header with the page's name. */
                               private val headed: Boolean = false) {
    fun build(level: PlayerMenuLevel, isRoot: Boolean): Built {
        val actions = LinkedHashMap<String, PlayerMenuAction>()
        var n = 0
        fun key(a: PlayerMenuAction): String { n++; return "a$n".also { actions[it] = a } }
        fun back(title: String) = if (isRoot) null else title
        fun check(c: de.paulherter.swiftly.rustcore.PlayerMenuChoice) =
            RowSpec.Check(key(c.action), c.label.text(), c.detail?.text(), c.selected)
        fun capsules(choices: List<de.paulherter.swiftly.rustcore.PlayerMenuChoice>, group: String): List<MenuCapsule> {
            choices.forEachIndexed { j, c -> actions["$group:$j"] = c.action }
            return choices.mapIndexed { j, c ->
                val w = c.label
                MenuCapsule("$j", if (w is PlayerMenuWords.Count) w.count.toString() else w.text())
            }
        }
        fun tabId(t: PlayerMenuTrackTab) = if (t == PlayerMenuTrackTab.SUBTITLES) "subtitles" else "audio"

        val spec: LevelSpec = when (level) {
            PlayerMenuLevel.Options -> {
                val rows = menus.options.rows.flatMap { r ->
                    val a = r.action
                    val line = a is PlayerMenuAction.Open && (a.level == PlayerMenuLevel.Sleep || a.level == PlayerMenuLevel.Quality)
                    val made = RowSpec.Value(key(a), r.title.text(), r.value.text())
                    if (line) listOf(made, RowSpec.Divider) else listOf(made)
                }
                val footer = menus.options.footer.mapNotNull { r ->
                    val a = r.action
                    when {
                        a is PlayerMenuAction.ReportProblem && !canReport -> null
                        a is PlayerMenuAction.LockScreen && !canLock -> null
                        // The phone's footer says "Sperren" (design); the core's longer "Bildschirm sperren" is the big screens' row text.
                        else -> FooterSpec(key(a), if (a is PlayerMenuAction.LockScreen) translated("Sperren") else r.title.text(),
                                           quiet = a is PlayerMenuAction.ReportProblem)
                    }
                }
                LevelSpec(rows = rows, footer = footer)
            }
            PlayerMenuLevel.Speed -> LevelSpec(backTitle = back(menus.speed.title.text()), rows = menus.speed.choices.map(::check))
            PlayerMenuLevel.Picture -> LevelSpec(backTitle = back(menus.picture.title.text()), rows = menus.picture.choices.map(::check))
            PlayerMenuLevel.Sleep -> {
                val p = menus.sleep
                val left = sleepDeadlineMs?.let { listOf(RowSpec.SleepLeft(it)) } ?: emptyList()
                LevelSpec(backTitle = back(p.title.text()), rows = left + p.choices.map(::check) + RowSpec.Capsules(
                    "minutes", p.minutesTitle.text(), capsules(p.minutes, "minutes"), p.minutes.indexOfFirst { it.selected }.takeIf { it >= 0 }?.toString()))
            }
            PlayerMenuLevel.Quality -> {
                val p = menus.quality
                LevelSpec(backTitle = back(p.title.text()),
                    rows = if (p.offered) listOf(check(p.original), RowSpec.Capsules("bitrate", p.bitrateTitle.text(), capsules(p.bitrates, "bitrate"),
                        p.bitrates.indexOfFirst { it.selected }.takeIf { it >= 0 }?.toString())) else emptyList(),
                    fixedRows = listOf(RowSpec.Toggle(key(p.badgeAction), p.badgeTitle.text(), p.badgeOn)))
            }
            PlayerMenuLevel.Together -> {
                val p = menus.together
                if (p == null) LevelSpec() else LevelSpec(backTitle = back(p.groupName),
                    rows = p.members.map { RowSpec.Person(it.name, it.status.text()) },
                    fixedRows = listOf(RowSpec.Action(key(p.leave.action), p.leave.title.text(), destructive = true, symbol = "rectangle.portrait.and.arrow.right")))
            }
            is PlayerMenuLevel.Tracks -> {
                val p = menus.tracks
                val subtitles = tab == PlayerMenuTrackTab.SUBTITLES
                val page = if (subtitles) p.subtitles else p.audio
                val rows = page.rows.map { RowSpec.Check(key(it.action), if (it.labelIsKey) PlayerMenuWords.Key(it.label).text() else it.label, null, it.selected) }
                    // **The bar is up before the stream answers**, so this menu can open too: with no audio track known yet, a quiet
                    // line says the rows are coming (the same spec rebuilds when the tracks arrive; mirrors `PlayerMenuSession.swift`).
                    .let { if (p.audio.rows.isEmpty() && !tracksArrived) it + RowSpec.Hint(translated("Spuren werden geladen …")) else it }
                val segs = p.tabs.map { MenuCapsule(tabId(it), (if (it == PlayerMenuTrackTab.SUBTITLES) p.subtitles else p.audio).title.text()) }
                val search = if (subtitles) page.search else null
                if (search != null) actions["search"] = search
                val time = if (subtitles) p.subtitleTime else p.audioTime
                val fixed = mutableListOf<RowSpec>(RowSpec.Value(key(time.action), time.title.text(), time.value.text()))
                if (subtitles) fixed += RowSpec.Value(key(p.look.action), p.look.title.text(), p.look.value.text())
                LevelSpec(segments = segs, segmentSelected = tabId(tab), search = search != null, rows = rows, fixedRows = fixed)
            }
            PlayerMenuLevel.SubtitleLook -> LevelSpec(backTitle = back(menus.look.title.text()),
                rows = menus.look.groups.mapIndexed { i, g ->
                    g.choices.forEachIndexed { j, c -> actions["g$i:$j"] = c.action }
                    RowSpec.Capsules("g$i", g.title.text(), g.choices.mapIndexed { j, c -> MenuCapsule("$j", c.label.text()) },
                        g.choices.indexOfFirst { it.selected }.takeIf { it >= 0 }?.toString(), compact = true)
                })
            is PlayerMenuLevel.TimeAdjust -> {
                val p = menus.time
                val t = p.tabs.firstOrNull { it.tab == tab } ?: p.tabs.firstOrNull()
                var step: StepSpec? = null
                if (t != null) {
                    actions["earlier"] = t.earlier.action
                    actions["later"] = t.later.action
                    t.reset?.let { actions["reset"] = it.action }
                    step = StepSpec(t.value, t.meaning.text(), t.earlier.title.text(), t.later.title.text(), t.reset?.title?.text().orEmpty(), t.reset != null)
                }
                LevelSpec(backTitle = back(p.title.text()), segments = p.tabs.map { MenuCapsule(tabId(it.tab), it.title.text()) },
                    segmentSelected = tabId(tab), step = step)
            }
            PlayerMenuLevel.Seasons, is PlayerMenuLevel.Episodes -> LevelSpec(backTitle = back(menus.episodes.seasonsTitle.text()), rows = menus.episodes.seasons.map(::check))
            PlayerMenuLevel.Handoff -> {
                val p = menus.handoff
                // The sheet's header already says "Übergeben an" (F-228); the boxes have no header of their own.
                val rows = mutableListOf<RowSpec>()
                if (!(headed && isRoot)) rows += RowSpec.Section(p.title.text())
                fun device(r: PlayerMenuDeviceRow) {
                    val a = r.action
                    val busy = a is PlayerMenuAction.Handoff && a.sessionId == handoffBusy
                    rows += RowSpec.Device(key(a), r.name, r.detail.orEmpty(), busy, handoffBusy == null || busy)
                }
                when (p.state) {
                    PlayerMenuHandoffState.LIST -> p.rows.forEach(::device)
                    else -> p.text?.let { rows += RowSpec.Hint(it.text()) }
                }
                // The system route row does not depend on other devices: it stays in every state (loading, empty, list).
                p.airplay?.let(::device)
                rows += RowSpec.Divider
                rows += RowSpec.Hint(p.note.text())
                LevelSpec(rows = rows)
            }
        }
        return Built(spec, actions)
    }
}

// MARK: The season list

/**
 * The season list of the Folgen sheet: the one menu that stays a box, hanging from the season button inside the sheet (iOS
 * `PlayerOptionsLayer(session: seasonMenu)`). Box, glass and motion are the design part's; the rows and what a press does come from the core.
 */
@Composable
internal fun PlayerSeasonMenu(session: PlayerMenuSession, menus: () -> PlayerMenus, press: (PlayerMenuAction) -> Unit, modifier: Modifier = Modifier) {
    val kind = session.kind
    // Closing keeps the box mounted while it goes back into its button, then the session lets go.
    LaunchedEffect(session.isOpen, kind) {
        if (!session.isOpen && kind == MenuKind.Seasons) { delay(300); session.finished() }
    }
    if (kind != MenuKind.Seasons) return
    val anchor = session.anchors[MenuKind.Seasons] ?: return
    val navigator = remember { SwiftlyMenuNavigator() }
    CompositionLocalProvider(LocalSwiftlyMenuLook provides rememberPlayerMenuLook()) {
        SwiftlyMenuPresenter(session.isOpen, anchor, navigator, close = { session.close() }, modifier = modifier.zIndex(8f), root = {
            val built = PlayerMenuSpecs(menus(), session.tab, session.handoffBusy, canReport = false, canLock = false).build(PlayerMenuLevel.Seasons, isRoot = true)
            SwiftlyMenuLevelView(built.part("l0"), { act -> if (act is SwiftlyMenuAction.Select) built.actions[act.id]?.let(press) })
        }, pushed = {})
    }
}

@Composable
internal fun Text16(text: String, color: Color, modifier: Modifier = Modifier, semibold: Boolean = false, size: Int = 15, lines: Int = 1) {
    androidx.compose.material3.Text(text, style = Theme.listTitle.copy(fontSize = size.sp, fontWeight = if (semibold) FontWeight.SemiBold else FontWeight.Normal),
        color = color, maxLines = lines, overflow = TextOverflow.Ellipsis, modifier = modifier)
}

// MARK: Core inputs and presses (the host side)

internal fun lookInfo(app: SwiftlyApplication) =
    de.paulherter.swiftly.rustcore.subtitleLookRead(app.settings.subtitleLook.takeIf { it.isNotEmpty() }?.toByteArray())

/** Every menu of the running player, built by the core from what the player shows now and what only this host knows. */
internal fun playerMenus(app: SwiftlyApplication, mediaWork: PlayItem, session: PlayerMenuSession, targets: List<PlayOutputChoice>,
                         seasons: List<Season>, shownSeason: String?): PlayerMenus {
    val e = app.settings
    val qualityShow = e.convertAllowed && mediaWork.plan?.url?.startsWith("file") != true && !mediaWork.inGroup
    fun rows(audio: Boolean, chosen: Int) = mediaWork.trackList(audio).map { (id, name) ->
        de.paulherter.swiftly.rustcore.PlayerTrackRow(id.toLong(), name, id == chosen, false, false, false)
    }
    val group = if (mediaWork.inGroup) app.gemeinsam.value.group else null
    return de.paulherter.swiftly.rustcore.playerMenusFor(
        de.paulherter.swiftly.rustcore.PlayerMenusState(
            tempo = mediaWork.tempo,
            sleep = if (mediaWork.sleepTime == 0) de.paulherter.swiftly.rustcore.PlayerMenuSleep.Off
                    else if (mediaWork.sleepEnd) de.paulherter.swiftly.rustcore.PlayerMenuSleep.EndOfEpisode
                    else de.paulherter.swiftly.rustcore.PlayerMenuSleep.Minutes(mediaWork.sleepTime.toUInt()),
            fill = mediaWork.picture == de.paulherter.swiftly.rustcore.PlayerPictureMode.FILL,
            quality = if (qualityShow) de.paulherter.swiftly.rustcore.PlayerQuality(e.alwaysDirectPlay, e.bitratesLimit.toLong()) else null,
            series = mediaWork.plan?.seriesIdentifier != null,
            hasChapters = mediaWork.chapterCount > 0,
            tracks = de.paulherter.swiftly.rustcore.PlayerTracks(rows(true, session.audioSelected), rows(false, session.subtitleSelected),
                session.subtitleSelected == -1, mediaWork.audioDelay.toLong(), mediaWork.subtitleDelay.toLong())),
        de.paulherter.swiftly.rustcore.PlayerMenusInputs(
            language = de.paulherter.swiftly.shared.Texts.language,
            techBadge = e.techBadge,
            group = group?.let { g -> de.paulherter.swiftly.rustcore.PlayerMenuGroup(g.name, g.participant.map {
                de.paulherter.swiftly.rustcore.PlayerMenuGroupMember(it, false, de.paulherter.swiftly.rustcore.PlayerMenuMemberStatus.WATCHING) }) },
            look = lookInfo(app),
            seasons = seasons.map { de.paulherter.swiftly.rustcore.SeasonRow(it.id, it.serverName, it.number?.toLong()) },
            shownSeason = shownSeason,
            handoff = de.paulherter.swiftly.rustcore.PlayerMenuHandoffInput.Devices(targets.map {
                de.paulherter.swiftly.rustcore.PlayerMenuHandoffDevice(it.deviceID, it.name, de.paulherter.swiftly.rustcore.TakeoverDevice.TV, null) }),
            system = if (app.isTv) de.paulherter.swiftly.rustcore.PlayerMenuSystem.ANDROID_TV else de.paulherter.swiftly.rustcore.PlayerMenuSystem.ANDROID)).withPicture(mediaWork.picture)
}

/** A press the box did not handle itself: the player's own intents go to the Media3 player, the rest to the app. */
internal fun playerMenuPress(app: SwiftlyApplication, mediaWork: PlayItem, session: PlayerMenuSession, run: kotlinx.coroutines.CoroutineScope,
                             close: () -> Unit, targets: List<PlayOutputChoice>, season: (String) -> Unit, search: () -> Unit,
                             lock: () -> Unit, action: PlayerMenuAction, together: () -> Unit, report: () -> Unit = {}) {
    val e = app.settings
    when (action) {
        is PlayerMenuAction.Player -> when (val i = action.intent) {
            is de.paulherter.swiftly.rustcore.PlayerIntent.SelectAudio -> { session.audioSelected = i.index.toInt(); mediaWork.audioFromHand(i.index.toInt()) }
            is de.paulherter.swiftly.rustcore.PlayerIntent.SelectSubtitle -> { session.subtitleSelected = i.index.toInt(); mediaWork.subtitleFromHand(i.index.toInt()) }
            is de.paulherter.swiftly.rustcore.PlayerIntent.AudioDelay -> mediaWork.delaySet(true, i.milliseconds.toInt())
            is de.paulherter.swiftly.rustcore.PlayerIntent.SubtitleOffsetStep -> mediaWork.subtitleOffsetStep(i.stepMs)
            de.paulherter.swiftly.rustcore.PlayerIntent.SubtitleOffsetReset -> mediaWork.delaySet(false, 0)
            is de.paulherter.swiftly.rustcore.PlayerIntent.Tempo -> mediaWork.tempoSet(i.tempo)
            is de.paulherter.swiftly.rustcore.PlayerIntent.Fill -> mediaWork.imageFillingSet(i.on)
            is de.paulherter.swiftly.rustcore.PlayerIntent.Picture -> mediaWork.pictureSet(i.mode)
            is de.paulherter.swiftly.rustcore.PlayerIntent.Sleep -> mediaWork.sleepChoose(i.minutes?.toInt() ?: 0)
            de.paulherter.swiftly.rustcore.PlayerIntent.SleepEndOfEpisode -> mediaWork.sleepEndOfEpisode()
            is de.paulherter.swiftly.rustcore.PlayerIntent.Quality -> {
                val limit = i.limit
                val before = e.alwaysDirectPlay to e.bitratesLimit
                if (limit == null) e.alwaysDirectPlay = true else { e.alwaysDirectPlay = false; e.bitratesLimit = limit.toInt() }
                if (before != (e.alwaysDirectPlay to e.bitratesLimit)) { app.qualityReport(); session.close(); run.launch { mediaWork.qualitySwitch() } }
            }
            else -> {}
        }
        is PlayerMenuAction.TechBadge -> e.techBadge = action.on
        is PlayerMenuAction.Look -> e.subtitleLook = String(de.paulherter.swiftly.rustcore.subtitleLookWrite(action.look))
        is PlayerMenuAction.SearchSubtitles -> { session.close(); search() }
        is PlayerMenuAction.SelectSeason -> { season(action.id); session.close() }
        is PlayerMenuAction.LeaveGroup -> mediaWork.finish(close)
        // Closes the menu, hides the controls and puts the lock overlay over everything (iOS `.lockScreen`).
        is PlayerMenuAction.LockScreen -> { session.close(); lock() }
        // Closes the menu and opens the report sheet (the core's `ReportIssueFlow`) with the position.
        is PlayerMenuAction.ReportProblem -> { session.close(); report() }
        is PlayerMenuAction.Handoff -> targets.firstOrNull { it.deviceID == action.sessionId }?.let { t ->
            session.handoffBusy = t.deviceID
            run.launch { mediaWork.handOver(t, close); session.handoffBusy = null }
        }
        // "Gemeinsam schauen" outside a group: the screen opens the sheet that starts one (iOS `.startTogether`).
        is PlayerMenuAction.StartTogether -> { together(); session.close() }
        // A level is opened by the menu itself, AirPlay is Apple's. No `else`: a new action of the core has to be answered here.
        is PlayerMenuAction.Open, is PlayerMenuAction.AirPlay -> {}
    }
}

/**
 * "noch 14 Min." under the sleep choices. **Display only**: the core holds the deadline as a point in time and words the
 * text (`playerSleepRemainingText`); this re-reads the clock once per second while the row is on screen (the
 * `produceState` ends with it). It decides and fires nothing (`Werkzeuge/lint-shell-timers.py` allows exactly this).
 */
@Composable
internal fun SleepLeftText(deadlineMs: Long) {
    val text by produceState<String?>(null, deadlineMs) {
        while (true) {
            value = de.paulherter.swiftly.rustcore.playerSleepRemainingText(deadlineMs, System.currentTimeMillis())
            kotlinx.coroutines.delay(1000) // display refresh
        }
    }
    text?.let { Text16(it, Theme.fontVeryQuiet, size = 13, modifier = Modifier.padding(horizontal = SwiftlyMenuMetric.pad.dp, vertical = 6.dp)) }   // token-lint: allow six-dp gap of the sleep remaining-time line (u1-9), tokenised in the design wave
}
