package de.paulherter.swiftly

import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.background
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.unit.dp
import de.paulherter.swiftly.design.SwiftlyTokens
import de.paulherter.swiftly.design.parts.SwiftlyChip
import de.paulherter.swiftly.design.parts.SwiftlyPageTabs
import de.paulherter.swiftly.design.parts.SwiftlyPosterRow
import de.paulherter.swiftly.design.parts.SwiftlyPosterRowSize
import de.paulherter.swiftly.design.parts.SwiftlyStatusAction
import de.paulherter.swiftly.design.parts.SwiftlyStatusMode
import de.paulherter.swiftly.design.parts.SwiftlyStatusPage
import de.paulherter.swiftly.design.parts.SwiftlyStatusPlacement
import de.paulherter.swiftly.rustcore.SeerrBadge
import de.paulherter.swiftly.shared.Glyph
import de.paulherter.swiftly.shared.Strength
import de.paulherter.swiftly.shared.Symbol
import de.paulherter.swiftly.shared.Theme
import de.paulherter.swiftly.design.smoothRoundedShape
import de.paulherter.swiftly.shared.translated

// The design parts the Seerr pages and the management hub are built from, in the app's look (the twin of `AppParts.chip`,
// `AppParts.bar` and the `SwiftlyStatusPage` calls in `RequestsView.swift`, `AdminQueueView.swift`, `ManagementHubView.swift`).

/** The row of chips under a page title (`pills`): one scrolling line on the page margin, `sm` between the chips, `md` above and below. */
@Composable
fun AppChipRow(content: @Composable RowScope.() -> Unit) {
    Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState(), flingBehavior = de.paulherter.swiftly.design.parts.rememberSwiftlyFling()).padding(horizontal = Theme.margin(LocalWide.current))
            .padding(vertical = SwiftlyTokens.Spacing.md.dp),
        horizontalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.sm.dp), verticalAlignment = Alignment.CenterVertically,
        content = content)
}

/** `AppParts.chip(title, symbol:)`: the package's chip with the app's glyph at 11. */
@Composable
fun AppChip(text: String, selected: Boolean = false, glyph: Glyph? = null, perform: () -> Unit) {
    SwiftlyChip(text, perform, selected = selected,
                icon = glyph?.let { g -> { Symbol(g, 11.dp, color = LocalContentColor.current) } })
}

/** How many wait, as a pill in the warning colour (`SeerrCountMark`): on Start's "Wartet auf dich" and the profile's "Verwaltung". */
@Composable
fun SeerrCountMark(count: Int) {
    if (count > 0) Text(count.toString(), style = Theme.badge.copy(fontFeatureSettings = "tnum"), color = Theme.reason,
                        modifier = Modifier.background(Theme.warning, CircleShape)
                            .padding(horizontal = SwiftlyTokens.Spacing.sm.dp, vertical = SwiftlyTokens.Spacing.xs.dp))
}

/** The tab bar of a hub page (`PageTab(title:selected:)`): the package's page tabs. */
@Composable
fun AppPageTabs(titles: List<String>, selected: Int, select: (Int) -> Unit) {
    SwiftlyPageTabs(titles, selected, select, Modifier.padding(horizontal = Theme.edgeSpacing).padding(bottom = SwiftlyTokens.Spacing.xs.dp))
}

/** A state of a list in the package's status page, inline under the page's title (`SwiftlyStatusPage(symbol:title:text:)`). */
@Composable
fun AppStatus(mode: SwiftlyStatusMode, glyph: Glyph, title: String, text: String? = null, retry: (() -> Unit)? = null) {
    SwiftlyStatusPage(
        mode, Modifier.fillMaxWidth().heightIn(min = 420.dp), SwiftlyStatusPlacement.Page,
        symbol = AppLogin.glyph(glyph), title = title, text = text, look = AppLogin.status,
        quiet = retry?.let { SwiftlyStatusAction(translated("Erneut versuchen"), perform = it) },
    )
}

/** "Seerr antwortet gerade nicht" as the offline status page, with the core's sentence if it brought one. */
@Composable
fun SeerrOffline(text: String?, retry: () -> Unit) =
    AppStatus(SwiftlyStatusMode.Offline, Glyph.WlanFrom, translated("Seerr antwortet gerade nicht"), text, retry)

/**
 * One request in a list (`RequestEntry`/`QueueEntry` summary): the package's poster row with "Film" / "Serie · …", the state in the
 * core's words with its mark and, while it is being fetched, the round bar. [extra] sits under the lines (verbs).
 */
@Composable
fun RequestPosterRow(title: String, poster: String?, meta: String, badge: SeerrBadge, modifier: Modifier = Modifier,
                     size: SwiftlyPosterRowSize = SwiftlyPosterRowSize.Regular, extra: @Composable ColumnScope.() -> Unit = {}) {
    SwiftlyPosterRow(title, modifier, size, poster = {
        ServerPicture(model = tmdbImage(poster, 185), contentDescription = null, contentScale = ContentScale.Crop,
                   modifier = Modifier.fillMaxSize().clip(smoothRoundedShape(Theme.cornerTile)).background(Theme.area))
    }, lines = {
        Text(meta, style = Theme.footnote, color = Theme.fontVeryQuiet, maxLines = 1)
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.xs.dp)) {
            Symbol(SeerrBadgeMark.glyph(badge.kind), 11.dp, color = SeerrBadgeMark.color(badge.kind), strength = Strength.Semibold, filled = false)
            Text(badge.line, style = Theme.tile,
                 color = SeerrBadgeMark.color(badge.kind), maxLines = 2)
        }
        badge.progress?.let { ProgressBar(it.toDouble(), Modifier.padding(top = SwiftlyTokens.Spacing.xs.dp), round = true) }
        extra()
    })
}

/** The words of a request row's second line: "Film" or "Serie", then what the core adds (`meta`). */
fun requestMeta(art: String, vararg more: String?): String =
    (listOf(translated(if (art == "tv") "Serie" else "Film")) + more.filterNotNull()).joinToString(" · ")
