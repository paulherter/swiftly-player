package de.paulherter.swiftly.tv

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import de.paulherter.swiftly.ServerPicture
import de.paulherter.swiftly.Choice
import de.paulherter.swiftly.SeerrEpisodeSeasons
import de.paulherter.swiftly.rustcore.SeerrEpisodeInfo
import de.paulherter.swiftly.seerrEpisodeTitle
import de.paulherter.swiftly.shared.Theme
import de.paulherter.swiftly.design.smoothRoundedShape

/**
 * Mirrors `SeerrEpisodes` on tvOS: the season's title is the season button, as on the series page, with the panel under it; with one
 * season it is a plain heading. The rows below are in the caller (one focus section each, so the page scrolls per row).
 */
@Composable
fun TvSeerrEpisodesHeading(episodes: SeerrEpisodeSeasons, pick: (Long) -> Unit, modifier: Modifier = Modifier,
                           /** The season button's requester, when the page opens on it. */
                           button: FocusRequester = remember { FocusRequester() }) {
    Row(modifier.padding(start = TvTheme.edgePage, bottom = 6.dp), verticalAlignment = Alignment.CenterVertically) {
        if (episodes.seasons.size > 1) TvCapsuleWithPanel(episodes.current.title, null, episodes.seasons.map { Choice(it.number.toString(), it.title) },
                                                         episodes.current.number.toString(), seasonTitle = true, circles = true, capsule = button) { w ->
            w.toLongOrNull()?.takeIf { it != episodes.current.number }?.let(pick)
        }
        else Text(episodes.current.title, style = TvTheme.rail, color = Theme.fontText)
    }
}

/** One episode: focusable so the remote can walk down the list (it has no action), the still in final size (tvOS pt / 2: 320 x 180, 16 around, 32 between, text 1100). */
@Composable
fun TvSeerrEpisodeRow(e: SeerrEpisodeInfo, modifier: Modifier = Modifier) {
    FocusArea(modifier.padding(horizontal = TvTheme.edgePage - 8.dp).fillMaxWidth(), magnifier = 1f, perform = {}) { focus ->
        Row(Modifier.fillMaxWidth().clip(smoothRoundedShape(TvTheme.cornerBox)).background(tvRowSurface(focus)).padding(8.dp),
            horizontalArrangement = Arrangement.spacedBy(16.dp)) {
            Box(Modifier.size(160.dp, 90.dp).clip(smoothRoundedShape(TvTheme.cornerCover)).background(Theme.area)) {
                e.still?.let { ServerPicture(model = it, contentDescription = null, contentScale = ContentScale.Crop, modifier = Modifier.fillMaxSize()) }
            }
            Column(Modifier.widthIn(max = 550.dp), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                Text(seerrEpisodeTitle(e), style = TvTheme.button, color = tvRowInk(focus, Theme.fontText), maxLines = 2, overflow = TextOverflow.Ellipsis)
                if (e.meta.isNotEmpty()) Text(e.meta, style = TvTheme.small, color = if (focus) tvRowQuiet(true) else Theme.fontVeryQuiet, maxLines = 1)
                e.overview?.let { Text(it, style = TvTheme.small, color = tvRowQuiet(focus), maxLines = 3, overflow = TextOverflow.Ellipsis) }
            }
        }
    }
}
