package de.paulherter.swiftly

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.dp
import de.paulherter.swiftly.design.SwiftlyTokens
import de.paulherter.swiftly.shared.Theme
import de.paulherter.swiftly.shared.translated

/**
 * **"Anfragen" as an area of the wide window** (iOS `SeerrRequestsPlace`): the Seerr rails and, under them, the person's own requests,
 * both from the parts the phone's Search tab and the profile use. No title line: the top row's field stands right over the content, as on Start.
 */
@Composable
fun RequestsPlace(app: SwiftlyApplication, open: (Destination) -> Unit) {
    val list = rememberLazyListState()
    ToTopEffect(list)
    val density = LocalDensity.current
    val offset by remember { derivedStateOf { if (list.firstVisibleItemIndex > 0) 100f else list.firstVisibleItemScrollOffset / density.density } }
    SeerrDiscoverLoad(app, app.search, 0)
    TabPage(app, translated(Region.Requests.title), { offset }, open, titleless = true,
        // The page's first picture (iOS `glowImage`): the first tile of the first rail.
        glowImage = app.search.discover?.rails?.firstOrNull()?.tiles?.firstOrNull()?.poster?.let { tmdbImage(it, 342) } ?: StartGlow.image) { headerDp ->
        LazyColumn(Modifier.fillMaxSize().areaContent(), flingBehavior = de.paulherter.swiftly.design.parts.rememberSwiftlyFling(), state = list,
            contentPadding = androidx.compose.foundation.layout.PaddingValues(top = headerDp, bottom = LocalTabRoom.current),
            verticalArrangement = Arrangement.spacedBy(Theme.railsSpacing)) {
            item(key = "entdecken") { SeerrDiscoverBlock(app, app.search.discover, open) }
            item(key = "anfragen") { Column(Modifier.padding(bottom = (SwiftlyTokens.Spacing.xl + SwiftlyTokens.Spacing.lg).dp)) { SeerrRequestsContent(app, open, embedded = true) } }
        }
    }
}
