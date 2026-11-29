package de.paulherter.swiftly.tv

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Dialog
import de.paulherter.swiftly.InsecureAsk
import de.paulherter.swiftly.shared.DesignTokens
import de.paulherter.swiftly.shared.Theme
import de.paulherter.swiftly.shared.smoothRoundedShape

/** The TV's dialog of the core's `InsecureServer` question: the first focus sits on the safe choice (cancel); Back cancels. */
@Composable
fun TvInsecureDialog(ask: InsecureAsk, answer: (Boolean) -> Unit) {
    val first = firstFocus()
    Dialog(onDismissRequest = { answer(false) }) {
        Column(Modifier.clip(smoothRoundedShape(Theme.cornerCard)).background(Theme.area).padding(DesignTokens.Tv.SPACE_TAB_PAD_H.dp), verticalArrangement = Arrangement.spacedBy(DesignTokens.Tv.SPACE_ROW_PAD_V.dp)) {
            Text(ask.question, style = TvTheme.body, color = Theme.font)
            Text(ask.detail, style = TvTheme.small, color = Theme.fontQuiet)
            Row(horizontalArrangement = Arrangement.spacedBy(DesignTokens.Tv.SPACE_SM.dp)) {
                TvButton(ask.decline, height = 52.dp, modifier = Modifier.focusRequester(first)) { answer(false) }
                TvButton(ask.allow, height = 52.dp) { answer(true) }
            }
        }
    }
}
