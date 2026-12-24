package de.paulherter.swiftly

import androidx.compose.runtime.Composable
import de.paulherter.swiftly.design.parts.SwiftlyMenuAction
import de.paulherter.swiftly.design.parts.SwiftlyMenuLevelSpec
import de.paulherter.swiftly.design.parts.SwiftlyMenuLevelView
import de.paulherter.swiftly.design.parts.SwiftlyMenuRowSpec
import de.paulherter.swiftly.rustcore.LiveChannelRow
import de.paulherter.swiftly.rustcore.LiveChannelsVmInterface
import de.paulherter.swiftly.rustcore.LivePhase
import de.paulherter.swiftly.rustcore.PlayerControls
import de.paulherter.swiftly.rustcore.PlayerMenuAction
import de.paulherter.swiftly.rustcore.PlayerMenuHandoffDevice
import de.paulherter.swiftly.rustcore.PlayerMenus
import de.paulherter.swiftly.rustcore.PlayerMenusInputs
import de.paulherter.swiftly.rustcore.PlayerIntent
import de.paulherter.swiftly.rustcore.PlayerPrefs
import de.paulherter.swiftly.rustcore.PlayerTracks
import de.paulherter.swiftly.rustcore.PlayerTransport
import de.paulherter.swiftly.rustcore.PlayerVm
import de.paulherter.swiftly.rustcore.TakeoverDevice
import kotlinx.coroutines.CancellationException

// The live session's side of the player (`PlayerPage` with a `LiveStore`): the core builds every menu level, every press goes back to it.

/**
 * What the core's live player decides by: the settings, on phone and TV alike (Apple `CorePlaybackBackend.prefs(app)`, which leaves
 * `networkFavorable` off for a channel). A channel has no quality row, its stream is always asked for without
 * a limit, as on Apple.
 */
internal fun livePlayerPrefs(settings: Settings, nextAutomatic: Boolean = settings.nextAutomatic) = PlayerPrefs(
    backSeconds = settings.backSeconds.toLong(), forwardSeconds = settings.forwardSeconds.toLong(),
    autoSkip = settings.introOutroAutomatic, nextAutomatic = nextAutomatic, networkFavorable = false,
    directPlay = settings.alwaysDirectPlay, bitrateLimit = settings.bitratesLimit.toLong(), convertAllowed = settings.convertAllowed)

/** "Mehrkanal-Ton (5.1)" counts for a channel as for a film, on phone and TV alike: off sends stereo out. Read before every tune. */
internal fun liveMultichannel(settings: Settings): Boolean = settings.multiChannelAudio

/**
 * Whether the core may carry out this press on a channel. The core offers no quality for a channel and ignores
 * the choice; this keeps an old way from sending one.
 */
internal fun liveCarriesOut(action: PlayerMenuAction): Boolean =
    !(action is PlayerMenuAction.Player && action.intent is PlayerIntent.Quality)

/** The parts of the live player its menus show, without what only the clock moves. */
internal data class LiveMenuState(val transport: PlayerTransport, val controls: PlayerControls, val tracks: PlayerTracks)

/**
 * Follows the channel's own player and hands over what its menus are built from (Apple `PlayerModel.observe`). The core keeps the
 * choice, so without this a pick in an open menu moved no mark until the menu was opened again.
 */
internal suspend fun followLiveMenuState(player: PlayerVm, show: (LiveMenuState) -> Unit) {
    var seen = player.version()
    while (true) {
        show(LiveMenuState(player.transport().copy(position = 0.0, subtitle = null, leap = null), player.controls(), player.tracks()))
        seen = try { player.changed(seen).version } catch (e: CancellationException) { throw e } catch (e: Exception) { return }
    }
}

/** Every menu of the live player, built by the core from the open session and what only this host knows. */
internal fun liveMenus(app: SwiftlyApplication, store: LiveStore, targets: List<PlayOutputChoice>): PlayerMenus {
    val settings = app.settings
    return store.menus(PlayerMenusInputs(
        language = de.paulherter.swiftly.shared.Texts.language, techBadge = settings.techBadge, group = null, look = lookInfo(app),
        seasons = emptyList(), shownSeason = null,
        handoff = store.handoffInput(targets.map { PlayerMenuHandoffDevice(it.deviceID, it.name, TakeoverDevice.TV, null) }),
        system = de.paulherter.swiftly.rustcore.PlayerMenuSystem.ANDROID))
}

/** A press of the live menus: the core runs the player's intents, what comes back is the shell's (settings, look, hand-over). */
internal fun livePress(app: SwiftlyApplication, store: LiveStore, targets: List<PlayOutputChoice>, action: PlayerMenuAction) {
    if (!liveCarriesOut(action)) return
    when (val rest = store.pressMenu(action)) {
        null -> {}
        is PlayerMenuAction.TechBadge -> app.settings.techBadge = rest.on
        is PlayerMenuAction.Look -> app.settings.subtitleLook = String(de.paulherter.swiftly.rustcore.subtitleLookWrite(rest.look))
        is PlayerMenuAction.Handoff -> targets.firstOrNull { it.deviceID == rest.sessionId }?.let { t -> store.handOver(t.deviceID, t.name) }
        else -> {}
    }
}

/** The channel the session is on or opening, if any. */
internal fun liveTunedId(phase: LivePhase): String? = when (phase) {
    is LivePhase.Selecting -> phase.channelId
    is LivePhase.Opening -> phase.channelId
    is LivePhase.Playing -> phase.channelId
    is LivePhase.Retuning -> phase.channelId
    is LivePhase.Failed -> phase.channelId
    else -> null
}

/**
 * What the player shows about its channel. Asked for by id: the rows are only those of the chosen group, and a channel opened from the
 * search need not be among them; the player then showed no name, programme, times or progress (F-444).
 */
internal fun livePlayerRow(phase: LivePhase, channels: LiveChannelsVmInterface): LiveChannelRow? =
    liveTunedId(phase)?.let { channels.rowOf(it) }

/** The tracks the open session plays, marked in the track menu. */
internal fun liveTrackMarks(store: LiveStore, session: PlayerMenuSession) {
    val t = store.tracks
    session.audioSelected = t?.audio?.firstOrNull { it.selected }?.index?.toInt() ?: -1
    session.subtitleSelected = if (t?.subtitlesOff == true) -1 else t?.subtitles?.firstOrNull { it.selected }?.index?.toInt() ?: -1
}

/** The channel list of the open group, drawn with the menu's own rows (iOS `channelBox`); it opens at the running channel, picking one tunes it. */
@Composable
internal fun LiveChannelLevel(store: LiveStore, picked: () -> Unit) {
    val tuned = store.tunedId
    val rows = store.menuChannels().map { SwiftlyMenuRowSpec.Check(it.id, it.name, it.number, it.id == tuned) }
    SwiftlyMenuLevelView(SwiftlyMenuLevelSpec(id = "channels", rows = rows, startsAt = tuned), { action ->
        if (action is SwiftlyMenuAction.Select) {
            picked()
            if (action.id != tuned) store.select(action.id)
        }
    })
}
