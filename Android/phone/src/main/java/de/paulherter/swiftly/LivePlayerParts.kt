package de.paulherter.swiftly

import androidx.compose.runtime.Composable
import de.paulherter.swiftly.design.parts.SwiftlyMenuAction
import de.paulherter.swiftly.design.parts.SwiftlyMenuLevelSpec
import de.paulherter.swiftly.design.parts.SwiftlyMenuLevelView
import de.paulherter.swiftly.design.parts.SwiftlyMenuRowSpec
import de.paulherter.swiftly.rustcore.PlayerMenuAction
import de.paulherter.swiftly.rustcore.PlayerMenuHandoffDevice
import de.paulherter.swiftly.rustcore.PlayerMenus
import de.paulherter.swiftly.rustcore.PlayerMenusInputs
import de.paulherter.swiftly.rustcore.TakeoverDevice

// The live session's side of the player (`PlayerPage` with a `LiveStore`): the core builds every menu level, every press goes back to it.

/** Every menu of the live player, built by the core from the open session and what only this host knows. */
internal fun liveMenus(app: SwiftlyApplication, store: LiveStore, targets: List<PlayOutputChoice>): PlayerMenus {
    val settings = app.settings
    return store.menus(PlayerMenusInputs(
        language = de.paulherter.swiftly.shared.Texts.language, techBadge = settings.techBadge, group = null, look = lookInfo(app),
        seasons = emptyList(), shownSeason = null,
        handoff = store.handoffInput(targets.map { PlayerMenuHandoffDevice(it.deviceID, it.name, TakeoverDevice.TV, null) }),
        airplay = false))
}

/** A press of the live menus: the core runs the player's intents, what comes back is the shell's (settings, look, hand-over). */
internal fun livePress(app: SwiftlyApplication, store: LiveStore, targets: List<PlayOutputChoice>, action: PlayerMenuAction) {
    when (val rest = store.pressMenu(action)) {
        null -> {}
        is PlayerMenuAction.TechBadge -> app.settings.techBadge = rest.on
        is PlayerMenuAction.Look -> app.settings.subtitleLook = String(de.paulherter.swiftly.rustcore.subtitleLookWrite(rest.look))
        is PlayerMenuAction.Handoff -> targets.firstOrNull { it.deviceID == rest.sessionId }?.let { t -> store.handOver(t.deviceID, t.name) }
        else -> {}
    }
}

/** The tracks the open session plays, marked in the track menu. */
internal fun liveTrackMarks(store: LiveStore, session: PlayerMenuSession) {
    val t = store.tracks
    session.audioSelected = t?.audio?.firstOrNull { it.selected }?.index?.toInt() ?: -1
    session.subtitleSelected = if (t?.subtitlesOff == true) -1 else t?.subtitles?.firstOrNull { it.selected }?.index?.toInt() ?: -1
}

/** The channel list of the open group, drawn with the menu's own rows (iOS `channelBox`); picking one tunes it. */
@Composable
internal fun LiveChannelLevel(store: LiveStore, picked: () -> Unit) {
    val tuned = store.tunedId
    val rows = store.menuChannels().map { SwiftlyMenuRowSpec.Check(it.id, it.name, it.number, it.id == tuned) }
    SwiftlyMenuLevelView(SwiftlyMenuLevelSpec(id = "channels", rows = rows), { action ->
        if (action is SwiftlyMenuAction.Select) {
            picked()
            if (action.id != tuned) store.select(action.id)
        }
    })
}
