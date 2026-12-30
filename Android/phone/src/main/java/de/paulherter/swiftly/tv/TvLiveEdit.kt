package de.paulherter.swiftly.tv

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.focusable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.key
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import de.paulherter.swiftly.LiveEditShows
import de.paulherter.swiftly.SwiftlyApplication
import de.paulherter.swiftly.design.SwiftlyTokens
import de.paulherter.swiftly.design.parts.SwiftlySkeletonRowKind
import de.paulherter.swiftly.design.parts.SwiftlySkeletonRows
import de.paulherter.swiftly.liveEditShows
import de.paulherter.swiftly.shared.Glyph
import de.paulherter.swiftly.shared.Theme
import de.paulherter.swiftly.shared.translated
import de.paulherter.swiftly.uniqueRowKeys

/**
 * **"Sender bearbeiten": one row per channel with Favorit and Sichtbar** (tvOS `TVLiveEditPage`; hidden only on this device).
 * Opened from "Startseite" in the settings; Back returns there.
 */
@Composable
fun TvLiveEditPage(app: SwiftlyApplication, back: () -> Unit) {
    BackHandler(onBack = back)
    val live = TvLiveHolder.model
    DisposableEffect(live) { live?.edit(true); onDispose { live?.edit(false) } }
    val channels = live?.editChannels.orEmpty()
    val rowKeys = remember(channels) { uniqueRowKeys(channels.map { it.id }) }
    val shows = liveEditShows(live?.editPage, channels.isNotEmpty())
    // Every state holds the focus itself: the channels may come after the page, or a retry may end in another state.
    val first = key(shows::class) { firstFocus() }
    val gap = tvDp(SwiftlyTokens.TV.Spacing.sm)
    val rowGap = tvDp(SwiftlyTokens.TV.Spacing.xs)
    Column(Modifier.fillMaxSize().background(Theme.reason).padding(TvTheme.edgePage), verticalArrangement = Arrangement.spacedBy(gap)) {
        Text(translated("Sender bearbeiten"), style = TvTheme.titleLarge, color = Theme.fontText)
        if (live != null) {
            // The catalogue's sentence names the Apple TV, the same in every language; this device is an Android TV.
            val hint = if (live.favouritesOnServer) translated("Ausgeblendete Sender fehlen überall, auch beim Umschalten. Gilt nur auf diesem Apple TV.")
                       else translated("Favoriten gelten nur auf diesem Apple TV. Ausgeblendete Sender fehlen überall, auch beim Umschalten.")
            Text(hint.replace("Apple TV", "Android TV"), style = TvTheme.small, color = Theme.fontQuiet)
            when (shows) {
            LiveEditShows.Loading -> SwiftlySkeletonRows(SwiftlySkeletonRowKind.Plain, 6, translated("Wird aktualisiert"), Modifier.focusRequester(first).focusable(),
                rowHeight = TvTheme.chipHeight.value, gap = rowGap.value, corner = TvTheme.cornerGrey.value, fill = Theme.area)
            is LiveEditShows.Empty -> TvEmpty(shows.notice.title, shows.notice.text, Glyph.Tv, shows.notice.actionLabel to { live.refreshGuide() }, Modifier.focusRequester(first))
            is LiveEditShows.Failed -> TvDisruption(app, shows.cause, buttonModifier = Modifier.focusRequester(first)) { live.refreshGuide() }
            LiveEditShows.Channels -> LazyColumn(Modifier.fillMaxWidth().weight(1f), verticalArrangement = Arrangement.spacedBy(rowGap), contentPadding = PaddingValues(vertical = rowGap)) {
                itemsIndexed(channels, key = { i, _ -> rowKeys[i] }) { i, c ->
                    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(gap)) {
                        Text(c.number + "  " + c.name, style = TvTheme.tile, color = Theme.fontText, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
                        val shown = c.id !in live.hiddenIds
                        TvChip(translated("Favorit"), c.favourite, (if (i == 0) Modifier.focusRequester(first) else Modifier)
                            .semantics { contentDescription = translated("Favorit, %@", c.name); selected = c.favourite }) { live.toggleFavourite(c.id) }
                        TvChip(translated("Sichtbar"), shown, Modifier.semantics { contentDescription = translated("Sichtbar, %@", c.name); selected = shown }) {
                            live.hide(c.id, shown)
                        }
                    }
                }
            }
            }
        }
    }
}

/** Channel numbers as people count them: 9 before 10, and 5.2 before 5.10 (tvOS sorts with `localizedStandardCompare`). */
internal val channelNumberOrder: Comparator<String> = Comparator { a, b ->
    val left = numberParts.findAll(a).map { it.value }.toList()
    val right = numberParts.findAll(b).map { it.value }.toList()
    for (i in 0 until minOf(left.size, right.size)) {
        val x = left[i].toBigIntegerOrNull(); val y = right[i].toBigIntegerOrNull()
        val order = if (x != null && y != null) x.compareTo(y) else left[i].compareTo(right[i], ignoreCase = true)
        if (order != 0) return@Comparator order
    }
    left.size - right.size
}
private val numberParts = Regex("[0-9]+|[^0-9]+")
