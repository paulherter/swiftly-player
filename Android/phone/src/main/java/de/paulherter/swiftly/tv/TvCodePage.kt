package de.paulherter.swiftly.tv

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import de.paulherter.swiftly.SwiftlyApplication
import de.paulherter.swiftly.design.SwiftlyTokens
import de.paulherter.swiftly.shared.Theme
import de.paulherter.swiftly.shared.translated

/** The `Destination.type` of a community address shown as a code; its id is "discord" or "fehler". */
internal const val TV_CODE_PAGE = "CodeSeite"

/** The heading and the sentence of a code page (tvOS `CommunityTarget`), as catalog keys. */
internal fun tvCodeTexts(target: String): Pair<String, String> = when (target) {
    "fehler" -> "Fehler melden" to "Scann den Code mit dem Handy. Deine App-Version steht dann schon im Issue."
    else -> "Swiftly hat einen Discord" to "Da kannst du Fragen stellen und Fehler melden. Neue Builds stehen da auch zuerst."
}

/** A community address as a QR code with the short address to type under it (tvOS `CodeHost`): the TV has no browser. Back closes. */
@Composable
internal fun TvCodePage(app: SwiftlyApplication, target: String, back: () -> Unit) {
    val space = SwiftlyTokens.TV.Spacing
    val (title, text) = tvCodeTexts(target)
    BackHandler(onBack = back)
    val focus = firstFocus()
    Box(Modifier.fillMaxSize().background(Theme.reason)) {
        Column(Modifier.fillMaxSize().padding(horizontal = TvTheme.edgePage, vertical = TvTheme.edgeTop),
               horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.Center) {
            Text(translated(title), style = TvTheme.titleLarge, color = Theme.fontText)
            Text(translated(text), style = TvTheme.body, color = Theme.fontQuiet, textAlign = TextAlign.Center,
                 modifier = Modifier.width(550.dp).padding(top = tvDp(space.sm)))
            Box(Modifier.padding(top = tvDp(space.xl + space.xs))) {
                QrCode(app.communityAddress(target), 180.dp, translated("QR-Code"), tvDp(2 * space.md))
            }
            Text(app.communityAddress(target + "Kurz"), style = TvTheme.body, color = Theme.fontText, modifier = Modifier.padding(top = tvDp(space.md)))
            TvButton(translated("Zurück"), modifier = Modifier.padding(top = tvDp(space.xl)).focusRequester(focus), perform = back)
        }
    }
}
