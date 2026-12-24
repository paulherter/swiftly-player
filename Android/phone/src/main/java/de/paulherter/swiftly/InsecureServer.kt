package de.paulherter.swiftly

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
