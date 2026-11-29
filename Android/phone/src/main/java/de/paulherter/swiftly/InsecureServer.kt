package de.paulherter.swiftly

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Dialog
import de.paulherter.swiftly.shared.DesignTokens
import de.paulherter.swiftly.shared.Theme
import de.paulherter.swiftly.shared.smoothRoundedShape
import org.json.JSONObject

/**
 * The core's `InsecureServer` question (https did not answer, the server is not on the local network): the texts come
 * from the core's catalog, the shell only shows them and forwards the answer (`insecure_answer`).
 */
data class InsecureAsk(val address: String, val host: String, val question: String, val detail: String,
                       val allow: String, val decline: String, val error: String) {
    companion object {
        /** The question inside a `linkUp` / `embyCheck` answer, `null` for a normal answer. */
        fun from(o: JSONObject): InsecureAsk? {
            val marked = o.optBoolean("unsicher") || o.optString("result") == "insecure"
            if (!marked || !o.has("frage")) return null
            return InsecureAsk(o.optString("adresse"), o.optString("host"), o.getString("frage"), o.optString("detail"),
                               o.optString("erlauben"), o.optString("ablehnen"), o.optString("fehler"))
        }
    }
}

/** The phone's dialog: "Abbrechen" (safe) on the left, "Trotzdem verbinden" on the right; Back and a tap outside cancel. */
@Composable
fun InsecureDialog(ask: InsecureAsk, answer: (Boolean) -> Unit) {
    Dialog(onDismissRequest = { answer(false) }) {
        Column(Modifier.clip(smoothRoundedShape(Theme.cornerCard)).background(Theme.area).padding(DesignTokens.Touch.SPACE_BLOCK_GAP.dp).semantics { contentDescription = "insecure-ask" },
               verticalArrangement = Arrangement.spacedBy(DesignTokens.Touch.SPACE_SM.dp)) {
            Text(ask.question, style = Theme.listTitle, color = Theme.font)
            Text(ask.detail, style = Theme.small, color = Theme.fontQuiet)
            Row(Modifier.padding(top = DesignTokens.Touch.SPACE_XS.dp), horizontalArrangement = Arrangement.spacedBy(DesignTokens.Touch.SPACE_SM.dp)) {
                Text(ask.decline, style = Theme.buttonText, color = Theme.font,
                     modifier = Modifier.clip(smoothRoundedShape(Theme.corner)).background(Theme.reason).tapOn { answer(false) }
                         .semantics { contentDescription = "insecure-cancel" }.padding(horizontal = DesignTokens.Touch.SPACE_LG.dp, vertical = DesignTokens.Touch.SPACE_MD.dp))
                Text(ask.allow, style = Theme.buttonText, color = Theme.warning,
                     modifier = Modifier.clip(smoothRoundedShape(Theme.corner)).background(Theme.reason).tapOn { answer(true) }
                         .semantics { contentDescription = "insecure-allow" }.padding(horizontal = DesignTokens.Touch.SPACE_LG.dp, vertical = DesignTokens.Touch.SPACE_MD.dp))
            }
        }
    }
}
