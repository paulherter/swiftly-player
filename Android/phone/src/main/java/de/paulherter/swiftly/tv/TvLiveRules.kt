package de.paulherter.swiftly.tv

import de.paulherter.swiftly.rustcore.LiveFailure
import de.paulherter.swiftly.rustcore.LiveGuideState
import de.paulherter.swiftly.rustcore.LivePhase

/** What the guide's area shows (tvOS `LiveGuideShows`). */
internal sealed interface LiveGuideShows {
    /** Nothing to draw yet, and an answer is on its way. */
    data object Loading : LiveGuideShows
    data object Empty : LiveGuideShows
    data object NoLiveTv : LiveGuideShows
    /** The first load failed and there is no channel to draw. `null` = no network. */
    data class Failed(val failure: LiveFailure?) : LiveGuideShows
    data object Grid : LiveGuideShows
}

/** The channels are known before their programmes: rows are drawn as soon as they exist (tvOS `liveGuideShows`). */
internal fun liveGuideShows(state: LiveGuideState, hasRows: Boolean): LiveGuideShows = when (state) {
    is LiveGuideState.Empty -> LiveGuideShows.Empty
    is LiveGuideState.NoLiveTv -> LiveGuideShows.NoLiveTv
    is LiveGuideState.Idle -> LiveGuideShows.Loading
    is LiveGuideState.Loading -> if (hasRows) LiveGuideShows.Grid else LiveGuideShows.Loading
    is LiveGuideState.Cached -> if (hasRows || !state.refreshing) LiveGuideShows.Grid else LiveGuideShows.Loading
    is LiveGuideState.Stale -> if (hasRows) LiveGuideShows.Grid else LiveGuideShows.Failed(state.failure)
    is LiveGuideState.NeverUpdated -> if (hasRows) LiveGuideShows.Grid else LiveGuideShows.Failed(state.failure)
    is LiveGuideState.Offline -> if (hasRows) LiveGuideShows.Grid else LiveGuideShows.Failed(null)
    is LiveGuideState.Live -> LiveGuideShows.Grid
}

/** The channel the session holds a stream for or is about to; `null` when nothing runs (a failed one holds none). */
internal fun liveHeldChannel(phase: LivePhase): String? = when (phase) {
    is LivePhase.Selecting -> phase.channelId
    is LivePhase.Opening -> phase.channelId
    is LivePhase.Playing -> phase.channelId
    is LivePhase.Retuning -> phase.channelId
    is LivePhase.Idle, is LivePhase.Closing, is LivePhase.Failed -> null
}

/** The channel to tune again on the return: only while the live player still stands there and nothing else was tuned meanwhile.
 *  On a failed one [held] is only a number typed just before Home. */
internal fun liveRejoins(held: String?, playerOpen: Boolean, phase: LivePhase): String? =
    held.takeIf { playerOpen && (phase is LivePhase.Idle || phase is LivePhase.Closing || phase is LivePhase.Failed) }
