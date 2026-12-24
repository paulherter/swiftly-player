package de.paulherter.swiftly.tv

import de.paulherter.swiftly.Choice
import de.paulherter.swiftly.SwiftlyApplication
import de.paulherter.swiftly.playOnChosen
import de.paulherter.swiftly.rustcore.MenuKind
import de.paulherter.swiftly.rustcore.MoreFactsInput
import de.paulherter.swiftly.rustcore.PlayOnDevice
import de.paulherter.swiftly.rustcore.detailMoreMenu
import de.paulherter.swiftly.shared.Glyph
import de.paulherter.swiftly.shared.Texts
import de.paulherter.swiftly.shared.translated

/**
 * **The "..." panel of a film or a series** (tvOS `moreActions`): the core's list (`DetailVm::more_menu`) for what there is and its words,
 * plus what only the page knows: a trailer that can be played, a description that is cut, the watch state. The order is `TitleActionRank`
 * on tvOS. The devices in reach are one entry, "Abspielen auf …", whose rows are [devices].
 */
internal class TvMore(val choices: List<Choice>, val icons: Map<String, Glyph>, val devices: List<Choice> = emptyList())

internal const val TV_MORE_TRAILER = "trailer"
internal const val TV_MORE_DESCRIPTION = "beschreibung"
internal const val TV_MORE_FROM_START = "vonvorn"
internal const val TV_MORE_RESET = "zuruecksetzen"
internal const val TV_MORE_NEXT = "naechste"
internal const val TV_MORE_WATCHED = "gesehen"
internal const val TV_MORE_METADATA = "metadaten"
internal const val TV_MORE_SHUFFLE = "zufall"
internal const val TV_MORE_TOGETHER = "gemeinsam"

/** tvOS `TitleActionRank`, top to bottom; "Nächste Folge" shares the place of "Von vorn", an unknown entry goes last. */
private val TV_MORE_RANK = listOf(setOf(TV_MORE_TRAILER), setOf(TV_MORE_DESCRIPTION), setOf(TV_MORE_FROM_START, TV_MORE_NEXT), setOf(TV_MORE_RESET),
    setOf(TV_MORE_WATCHED), setOf(TV_MORE_SHUFFLE), setOf(TV_MORE_TOGETHER), setOf(PLAY_ON_GROUP), setOf(TV_MORE_METADATA))

/** The entries in the order of [TV_MORE_RANK]; equal ranks keep the order they came in. */
internal fun <T> tvMoreRanked(entries: List<T>, id: (T) -> String): List<T> =
    entries.sortedBy { e -> TV_MORE_RANK.indexOfFirst { id(e) in it }.let { if (it < 0) TV_MORE_RANK.size else it } }

internal fun tvMore(app: SwiftlyApplication, series: Boolean, planKnown: Boolean, begun: Boolean, together: Boolean,
                    trailer: Boolean, watched: Boolean, descriptionCut: Boolean = false): TvMore {
    val devices = app.playTargets.value.map { PlayOnDevice(it.deviceID, it.name) }
    val list = detailMoreMenu(Texts.language,
        MoreFactsInput(series = series, planKnown = planKnown, begun = begun, together = together, downloadButton = false, playOn = devices))
    val rows = ArrayList<Triple<String, String, Glyph>>()
    if (trailer) rows.add(Triple(TV_MORE_TRAILER, translated("Trailer"), Glyph.Film))
    if (descriptionCut) rows.add(Triple(TV_MORE_DESCRIPTION, translated("Beschreibung"), Glyph.TextLeft))
    rows.add(Triple(TV_MORE_WATCHED, translated(if (watched) "Als ungesehen markieren" else "Als gesehen markieren"),
                    if (watched) Glyph.EyeSlash else Glyph.CheckmarkCircle))
    val offered = ArrayList<Choice>()
    for (e in list) {
        val (id, glyph) = when (val k = e.kind) {
            is MenuKind.PlayOn -> {
                offered.add(Choice(de.paulherter.swiftly.PLAY_ON_PREFIX + k.id, app.playTargets.value.firstOrNull { it.deviceID == k.id }?.name ?: e.text))
                de.paulherter.swiftly.PLAY_ON_PREFIX + k.id to Glyph.Tv
            }
            is MenuKind.PlayFromStart, is MenuKind.PlayEpisodeFromStart -> TV_MORE_FROM_START to Glyph.Rewind
            is MenuKind.ResetProgress -> TV_MORE_RESET to Glyph.ResetCircle
            is MenuKind.NextEpisode -> TV_MORE_NEXT to Glyph.Skip
            is MenuKind.RefreshMetadata -> TV_MORE_METADATA to Glyph.Reload
            is MenuKind.Shuffle -> TV_MORE_SHUFFLE to Glyph.Shuffle
            is MenuKind.Together -> TV_MORE_TOGETHER to Glyph.Cluster
            // Only a trailer that can be played is offered (`trailer`), never the core's guess.
            is MenuKind.Trailer -> continue
            else -> continue
        }
        rows.add(Triple(id, e.text, glyph))
    }
    val ranked = tvMoreRanked(foldPlayOn(rows)) { it.first }
    return TvMore(ranked.map { Choice(it.first, it.second) }, ranked.associate { it.first to it.third }, offered)
}
