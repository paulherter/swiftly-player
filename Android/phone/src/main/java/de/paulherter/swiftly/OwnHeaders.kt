package de.paulherter.swiftly

import de.paulherter.swiftly.rustcore.legacyOwnHeadersCleaned
import de.paulherter.swiftly.rustcore.legacyOwnHeadersFields
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.wrapContentWidth
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshots.SnapshotStateList
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.unit.dp
import de.paulherter.swiftly.design.SwiftlyFold
import de.paulherter.swiftly.design.SwiftlyTokens
import de.paulherter.swiftly.shared.Motion
import de.paulherter.swiftly.shared.InputField
import de.paulherter.swiftly.shared.PrimaryButton
import de.paulherter.swiftly.shared.Strength
import de.paulherter.swiftly.shared.Theme
import de.paulherter.swiftly.shared.Symbol
import de.paulherter.swiftly.shared.Glyph
import de.paulherter.swiftly.shared.translated
import org.json.JSONArray
import org.json.JSONObject
import java.util.UUID

/**
 * One row in "Advanced": name and value of a custom header. Mirrors `Kopfzeile` in `LoginModel.swift`.
 * **Its own id, not the index.** Removing the second of three rows must not make the third's
 * value slide into the second while the user is still typing.
 */
class HeaderRow(name: String = "", value: String = "") {
    val id: String = UUID.randomUUID().toString()
    var name by mutableStateOf(name)
    var value by mutableStateOf(value)
    /** Swiftly sets this one itself; the row says so instead of silently doing nothing. */
    val locked: Boolean get() = de.paulherter.swiftly.rustcore.legacyHeaderLocked(name)
}

/** The rows as JSON `[{"name","wert"}]` for the core, which sanitises them with the same gate as everywhere. */
fun List<HeaderRow>.asJson(): String =
    JSONArray(map { JSONObject().put("name", it.name).put("wert", it.value) }).toString()

/** What of it may go out: `OwnHeaders.cleaned`, as JSON. */
fun List<HeaderRow>.cleaned(): String = legacyOwnHeadersCleaned(asJson())

fun headerRowOut(json: String): List<HeaderRow> = runCatching {
    val a = JSONArray(json)
    (0 until a.length()).map { a.getJSONObject(it).let { o -> HeaderRow(o.optString("name"), o.optString("wert")) } }
}.getOrDefault(emptyList())

/**
 * **The headers for a request to this address:** `OwnHeaders.felder(fuer:)` in the package.
 * Empty for any foreign host (TMDB, foreign images) and for everyone who entered nothing.
 */
fun ownHeadersFields(address: String): Map<String, String> {
    val o = runCatching { JSONObject(legacyOwnHeadersFields(address)) }.getOrNull() ?: return emptyMap()
    return o.keys().asSequence().associateWith { o.getString(it) }
}

/**
 * **Coil (OkHttp) sends the custom headers along** for posters, backdrops, tile sheets. Mirrors
 * `ImageCache` with `.withOwnHeaders` on Apple. Without an entry the request stays as it was.
 * VLC cannot take arbitrary headers; streams are excluded, as on Apple.
 */
object OwnHeadersCatch : okhttp3.Interceptor {
    override fun intercept(chain: okhttp3.Interceptor.Chain): okhttp3.Response {
        val petition = chain.request()
        val fields = ownHeadersFields(petition.url.toString())
        if (fields.isEmpty()) return chain.proceed(petition)
        val new = petition.newBuilder()
        fields.forEach { (name, value) -> new.header(name, value) }
        return chain.proceed(new.build())
    }
}

/**
 * **"Advanced": custom headers for a service in front of the server.** Mirrors
 * `AdvancedSection` in `AdvancedSection.swift`.
 * Cloudflare Access, Authelia, Authentik, Pangolin: whoever protects Jellyfin or Seerr this way
 * lets the app through only with certain headers (issue #4). Everyone else never needs it, hence
 * **collapsed and empty**; whoever does not open it sees no change. The values are credentials:
 * entered masked, stored in the vault, never logged.
 */
@Composable
fun AdvancedSection(rows: SnapshotStateList<HeaderRow>, expanded: Boolean = false, modifier: Modifier = Modifier, intro: String? = null) {
    var opened by rememberSaveable { mutableStateOf(false) }
    // Whoever already entered headers should see them.
    LaunchedEffect(Unit) { if (rows.isNotEmpty()) opened = true }
    // Opening the fold shows one empty Name | Wert row (empty rows never go out: the core cleans them).
    LaunchedEffect(opened) { if (opened && rows.isEmpty()) rows.add(HeaderRow()) }
    val rotation by animateFloatAsState(if (opened) 90f else 0f, Motion.reveal(), label = "erweitert")
    Column(modifier.fillMaxWidth()) {
        if (!expanded) {
            Row(Modifier.align(Alignment.CenterHorizontally).heightIn(min = 44.dp).tapOn { opened = !opened },
                verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.xs.dp)) {
                Text(translated("Erweitert"), style = Theme.small, color = Theme.fontQuiet)
                Symbol(Glyph.AngleRight, 11.dp, Modifier.rotate(rotation), color = Theme.fontQuiet, strength = Strength.Semibold)
            }
        }
        SwiftlyFold(opened || expanded) {
            Column(Modifier.padding(top = if (expanded) 0.dp else SwiftlyTokens.Spacing.sm.dp), verticalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.sm.dp)) {
                Text(intro?.takeIf { it.isNotEmpty() } ?: translated(if (expanded) "Für einen Dienst vor deinem Server, etwa Cloudflare Access, Authelia oder Pangolin. Swiftly schickt die Header nur an diese Adresse."
                          else "Nur nötig, wenn vor deinem Server noch ein Dienst sitzt, etwa Cloudflare Access, Authelia oder Pangolin. Swiftly schickt die Header nur an diese Adresse."),
                     style = Theme.small, color = Theme.fontVeryQuiet)
                rows.forEach { row ->
                    androidx.compose.runtime.key(row.id) {
                        Column(Modifier.padding(top = SwiftlyTokens.Spacing.xs.dp), verticalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.sm.dp)) {
                            // Name and value side by side, an x at the end.
                            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.sm.dp)) {
                                InputField(row.name, { row.name = it }, null, translated("Name"), Modifier.weight(1f))
                                // autofill-ok: header value, not an account password
                                InputField(row.value, { row.value = it }, null, translated("Wert"), Modifier.weight(1f), secret = true, eye = false)
                                Box(Modifier.size(44.dp).tapOn { rows.removeAll { it.id == row.id } },
                                    contentAlignment = Alignment.Center) {
                                    Symbol(Glyph.Cross, 18.dp, color = Theme.fontVeryQuiet, description = translated("Header entfernen"))
                                }
                            }
                            if (row.locked) {
                                Text(translated("Den setzt Swiftly selbst."), style = Theme.small, color = Theme.warning)
                            }
                        }
                    }
                }
                Box(Modifier.padding(top = SwiftlyTokens.Spacing.xs.dp)) {
                    LoginDock.Secondary(translated("Header hinzufügen"), Glyph.Plus) { rows.add(HeaderRow()) }
                }
            }
        }
    }
}

/** Rows for "Advanced", empty at first, like `@State private var headers: [Kopfzeile] = []`. */
@Composable
fun rememberHeaderRow(): SnapshotStateList<HeaderRow> = remember { mutableStateListOf() }

/**
 * **The custom headers of the server the app is currently connected to** (Settings → Server).
 * Mirrors `OwnHeadersPage`. Saving applies immediately to every further request, also images and downloads.
 */
@Composable
fun OwnHeadersPage(app: SwiftlyApplication, back: () -> Unit) {
    val server = app.activeServer()
    val rows = remember { mutableStateListOf<HeaderRow>().apply { addAll(headerRowOut(app.ownHeaders(server))) } }
    var secured by remember { mutableStateOf(legacyOwnHeadersCleaned(app.ownHeaders(server))) }
    SettingPage(translated("Eigene Header"), back) {
        // `formWidth`, centred in a wide window (iOS `OwnHeadersPage`).
        Column(Modifier.fillMaxWidth().wrapContentWidth(if (LocalWide.current) Alignment.CenterHorizontally else Alignment.Start).widthIn(max = Theme.formWidth)
                   .padding(horizontal = Theme.edgeSpacing).padding(top = SwiftlyTokens.Spacing.sm.dp)) {
            AdvancedSection(rows, expanded = true)
            if (rows.cleaned() != secured && server != null) {
                PrimaryButton(translated("Sichern"), modifier = Modifier.padding(top = SwiftlyTokens.Spacing.xl.dp)) {
                    app.ownHeadersSafe(rows.asJson(), server)
                    secured = legacyOwnHeadersCleaned(app.ownHeaders(server))
                }
            }
        }
    }
}
