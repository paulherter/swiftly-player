package de.paulherter.swiftly

import de.paulherter.swiftly.design.parts.SwiftlySwitcher
import de.paulherter.swiftly.design.parts.SwiftlySwitcherMode
import de.paulherter.swiftly.design.parts.SwiftlySwitcherPerson
import de.paulherter.swiftly.design.smoothRoundedShape
import de.paulherter.swiftly.support.SupporterAvatarHeart
import de.paulherter.swiftly.shared.Glyph
import de.paulherter.swiftly.shared.Symbol
import de.paulherter.swiftly.shared.Strength
import androidx.compose.foundation.background
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.pager.HorizontalPager
import androidx.compose.foundation.pager.rememberPagerState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.boundsInRoot
import androidx.compose.ui.platform.LocalDensity
import de.paulherter.swiftly.shared.motionReduced
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import coil3.compose.SubcomposeAsyncImage
import de.paulherter.swiftly.design.parts.swiftlySheetListFade
import de.paulherter.swiftly.shared.Theme
import de.paulherter.swiftly.shared.translated
import de.paulherter.swiftly.design.SwiftlyTokens
import de.paulherter.swiftly.design.parts.SwiftlyAvatar
import org.json.JSONArray
import org.json.JSONObject

// MARK: Building blocks

/**
 * Mirrors `ProfileCharacter`: the package's `SwiftlyAvatar`, a grey circle with the first letter and the server's picture on top when there
 * is one. The circle stays empty while the picture is fetched. [highlighted] (the active one of several servers) rings it in the accent.
 */
@Composable
fun ProfileCharacter(name: String, image: String?, size: Dp, highlighted: Boolean = false) {
    val ring = if (highlighted) Theme.accent else Theme.margin
    val width = (if (highlighted) 1.5f else 1f) / (if (Theme.tvMode) 2f else 1f)
    if (image == null) SwiftlyAvatar(name, size, Modifier.semantics { contentDescription = name }, ring = ring, ringWidth = width.dp)
    else {
        val miss = rememberPictureMiss(image)
        androidx.compose.runtime.key(miss.tries) { SubcomposeAsyncImage(
        model = image, contentDescription = name, contentScale = ContentScale.Crop, modifier = Modifier.size(size),
        loading = { SwiftlyAvatar(name, size, ring = ring, ringWidth = width.dp, awaiting = true) },
        error = { SwiftlyAvatar(name, size, ring = ring, ringWidth = width.dp) },
        success = { SwiftlyAvatar(name, size, picture = painter, ring = ring, ringWidth = width.dp) },
        onLoading = { miss.starts() }, onSuccess = { PictureProbe.shared.came(miss) }, onError = { miss.failed(PictureRetry.mayPass(it.result.throwable)) }) }
    }
}

// MARK: Account cards

private data class AccountEntry(val identifier: String, val name: String, val active: Boolean, val image: String?)
private data class ServerCard(val address: String, val host: String, val active: Boolean, val kind: ServerKind, val accounts: List<AccountEntry>)

/**
 * Mirrors `Kontokarte` in `ProfileView.swift`: one card per server. In front the account that is
 * current, below it the others and a plus as a field. **Edge to edge, no peek:** with one server
 * nothing hints at swiping; from two the cards page, with dots below. Switching does not sign out;
 * the abandoned account stays valid for the way back.
 */
@Composable
fun AccountCards(app: SwiftlyApplication, server: Pair<String, String>?, open: (Destination) -> Unit) {
    val bundle = app.store.accounts.orEmpty()
    val cards = remember(bundle) {
        JSONArray(KernRules.bundleOverview(bundle)).let { a ->
            (0 until a.length()).map { i ->
                a.getJSONObject(i).let { o ->
                    ServerCard(o.getString("adresse"), o.getString("host"), o.getBoolean("aktiv"), ServerKind.from(o.optString("art")),
                        o.getJSONArray("konten").let { k -> (0 until k.length()).map { j -> k.getJSONObject(j).let { e ->
                            AccountEntry(e.getString("kennung"), e.getString("name"), e.getBoolean("aktiv"), if (e.isNull("bild")) null else e.getString("bild"))
                        } } })
                }
            }
        }
    }
    if (cards.size <= 1) {
        cards.firstOrNull()?.let { CardView { CardContent(app, it, multiple = false, server, open) } }
        return
    }
    val leaves = rememberPagerState(initialPage = cards.indexOfFirst { it.active }.coerceAtLeast(0)) { cards.size }
    Column {
        HorizontalPager(leaves, verticalAlignment = Alignment.Top) { i -> CardView { CardContent(app, cards[i], multiple = true, server, open) } }
        Row(Modifier.fillMaxWidth().padding(top = 10.dp), horizontalArrangement = Arrangement.spacedBy(7.dp, Alignment.CenterHorizontally)) {
            cards.indices.forEach { i ->
                Box(Modifier.size(6.dp).clip(CircleShape).background(if (i == leaves.currentPage) Theme.font else Theme.fontVeryQuiet))
            }
        }
    }
}

/**
 * **The list of every account** (iOS `AccountSwitchList`, the "Konten" group of "Konto"): a row per person with the kind and the server, the check on the
 * account in use; a tap switches to it.
 */
@Composable
fun AccountList(app: SwiftlyApplication) {
    val bundle = app.store.accounts.orEmpty()
    val people = remember(bundle, app.accountSwitch.intValue) {
        JSONArray(KernRules.bundleOverview(bundle)).let { a ->
            (0 until a.length()).flatMap { i ->
                val card = a.getJSONObject(i)
                val kind = ServerKind.from(card.optString("art"))
                // The connected server by its name, every other by its address (iOS `serverLabel(for:)`).
                val host = if (card.getBoolean("aktiv")) app.serverName.value.orEmpty().ifEmpty { card.getString("host") } else card.getString("host")
                val konten = card.getJSONArray("konten")
                (0 until konten.length()).map { j ->
                    val e = konten.getJSONObject(j)
                    SwiftlySwitcherPerson(e.getString("kennung"), e.getString("name"), "${kind.shownName} \u00b7 $host",
                        image = if (e.isNull("bild")) null else e.getString("bild"), active = card.getBoolean("aktiv") && e.getBoolean("aktiv"))
                }
            }
        }
    }
    SwiftlySwitcher(SwiftlySwitcherMode.List, people,
        checkGlyph = { Symbol(Glyph.Checkmark, 16.dp, color = Theme.accent, strength = Strength.Semibold) }, accent = Theme.accent, line = Theme.line,
        pick = { id -> if (people.firstOrNull { it.id == id }?.active != true) AccountSwitchTransition.start(app, id, "", null, androidx.compose.ui.geometry.Rect.Zero, Theme.groupsArea, 1f, true) })
}

/**
 * The profile's account card (iOS `AccountPane(compact: true)`): only the header line, name and server, with the chevron; a tap
 * opens "Konto", where the accounts and every account action live. With several accounts "Wechseln" opens the same page.
 */
@Composable
fun AccountCardCompact(app: SwiftlyApplication, server: Pair<String, String>?, open: (Destination) -> Unit) {
    val bundle = app.store.accounts.orEmpty()
    val servers = remember(bundle) {
        JSONArray(KernRules.bundleOverview(bundle)).let { a -> (0 until a.length()).map { a.getJSONObject(it) } }
    }
    val active = servers.firstOrNull { it.getBoolean("aktiv") } ?: servers.firstOrNull() ?: return
    val accounts = active.getJSONArray("konten").let { k -> (0 until k.length()).map { k.getJSONObject(it) } }
    val front = accounts.firstOrNull { it.getBoolean("aktiv") } ?: accounts.firstOrNull() ?: return
    val kind = ServerKind.from(active.optString("art"))
    val name = front.getString("name")
    val image = if (front.isNull("bild")) null else front.getString("bild")
    // The ring marks the signed-in person once there is more than one server; "Wechseln" shows with more than one account.
    val several = servers.sumOf { it.getJSONArray("konten").length() } > 1
    CardView {
        Row(Modifier.fillMaxWidth().then(shownMark("Konto")), verticalAlignment = Alignment.CenterVertically) {
            Row(Modifier.weight(1f).pressRow { open(Destination("konto", translated("Konto"), "Konto")) }.padding(SwiftlyTokens.Spacing.lg.dp),
                verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.rowPadV.dp)) {
                Box {
                    ProfileCharacter(name, image, 56.dp, highlighted = servers.size > 1)
                    SupporterAvatarHeart(app, 56.dp)
                }
                Column(Modifier.weight(1f)) {
                    AccountCardName(name, oneLine = several && LocalWide.current)
                    val row = server?.first?.takeIf { it.isNotEmpty() } ?: app.serverName.value.orEmpty()
                    val sub = server?.second?.takeIf { it.isNotEmpty() }?.let { "${kind.shownName} $it" } ?: ""
                    Text(row.ifEmpty { " " }, style = Theme.footnote, color = Theme.fontVeryQuiet, maxLines = 3, overflow = TextOverflow.Ellipsis)
                    Text(sub.ifEmpty { " " }, style = Theme.footnote, color = Theme.fontVeryQuiet, maxLines = 2, overflow = TextOverflow.Ellipsis)
                }
                // The chevron stands on the edge of the rows below it, not on the header's own margin.
                if (!several) Symbol(Glyph.AngleRight, 13.dp, Modifier.padding(end = Theme.edgeSpacing - SwiftlyTokens.Spacing.lg.dp), color = Theme.font, strength = Strength.Semibold)
            }
            if (several) {
                // On a tablet the card stands in a column narrower than a phone: the words on the left bring their own space, and the
                // phone's margin is enough at the edge. With the wide one on both sides name and server broke inside the word (F-412).
                Box(Modifier.padding(start = if (LocalWide.current) 0.dp else Theme.edgeSpacing, end = Theme.edgeNarrow)) { de.paulherter.swiftly.design.parts.SwiftlyButton(translated("Wechseln"),
                    de.paulherter.swiftly.design.parts.SwiftlyButtonStyle(de.paulherter.swiftly.design.parts.SwiftlyButtonMode.Secondary,
                        size = de.paulherter.swiftly.design.parts.SwiftlyButtonSize.Compact, stretches = false, look = AppLogin.buttons),
                    { accountSwitchSheetShow(app, servers) }) }
            }
        }
    }
}

/** The name on the account card; [oneLine]: it shrinks to 0.8 and then ends in "…", never inside a word. */
@Composable
internal fun AccountCardName(name: String, oneLine: Boolean) {
    val style = Theme.categoryLarge
    if (!oneLine) { Text(name, style = style, color = Theme.font); return }
    androidx.compose.foundation.text.BasicText(name, style = style.copy(color = Theme.font), maxLines = 1, softWrap = false, overflow = TextOverflow.Ellipsis,
        autoSize = androidx.compose.foundation.text.TextAutoSize.StepBased(minFontSize = style.fontSize * 0.8f, maxFontSize = style.fontSize, stepSize = style.fontSize * 0.02f))
}

/** "Konto wechseln" (iOS `AccountSwitchSheet`): every account in the bundle as a row, the signed-in one ticked. */
private fun accountSwitchSheetShow(app: SwiftlyApplication, servers: List<JSONObject>) {
    val people = servers.flatMap { server ->
        // The connected server by its name, every other by its address (iOS `serverLabel(for:)`).
        val host = if (server.getBoolean("aktiv")) app.serverName.value.orEmpty().ifEmpty { server.optString("host") } else server.optString("host")
        val kind = ServerKind.from(server.optString("art")).shownName
        server.getJSONArray("konten").let { k -> (0 until k.length()).map { k.getJSONObject(it) } }.map { e ->
            de.paulherter.swiftly.design.parts.SwiftlySwitcherPerson(e.getString("kennung"), e.getString("name"), under = "$kind · $host",
                image = if (e.isNull("bild")) null else e.getString("bild"), active = e.getBoolean("aktiv") && server.getBoolean("aktiv"))
        }
    }
    app.sheet.value = SheetRequest(translated("Konto wechseln"), emptyList(), null, content = { close ->
        val list = rememberScrollState()
        Column(Modifier.heightIn(max = de.paulherter.swiftly.design.parts.SwiftlyPartsTheme.sheetListMax.dp)
            .swiftlySheetListFade(list).verticalScroll(list, flingBehavior = de.paulherter.swiftly.design.parts.rememberSwiftlyFling())) {
            de.paulherter.swiftly.design.parts.SwiftlySwitcher(de.paulherter.swiftly.design.parts.SwiftlySwitcherMode.List, people,
                checkGlyph = AppLogin.glyph(Glyph.Checkmark, 16f), accent = Theme.accent, line = Theme.line,
                pick = { id -> close(); if (!people.first { it.id == id }.active) app.switchAccount(id) })
        }
        de.paulherter.swiftly.design.parts.SwiftlySheetLine()
        de.paulherter.swiftly.design.parts.SwiftlySheetCancel(perform = close)
    }) {}
}

@Composable
private fun CardContent(app: SwiftlyApplication, card: ServerCard, multiple: Boolean, server: Pair<String, String>?, open: (Destination) -> Unit) {
    val front = card.accounts.firstOrNull { it.active } ?: card.accounts.firstOrNull() ?: return
    val other = card.accounts.filter { it.identifier != front.identifier }
    // The own header row switches nothing; that of a foreign server switches there.
    // **Switching, with motion** (`AccountSwitchTransition`): the image lifts off from here.
    val density = LocalDensity.current.density
    val calm = motionReduced()
    val headerFrame = remember { arrayOf(androidx.compose.ui.geometry.Rect.Zero) }
    Row(Modifier.fillMaxWidth().then(if (!card.active) Modifier.pressRow {
            AccountSwitchTransition.start(app, front.identifier, front.name, front.image, headerFrame[0], Theme.groupsArea, density, calm)
        } else Modifier).padding(16.dp),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(14.dp)) {
        Box(Modifier.onGloballyPositioned { headerFrame[0] = it.boundsInRoot() }) {
            ProfileCharacter(front.name, front.image, 56.dp, highlighted = card.active && multiple)
            // The supporter heart, on this device's own account only.
            if (card.active) SupporterAvatarHeart(app, 56.dp)
        }
        Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
            // 17 Semibold, the sheet heading: the name is the subject of the card, not a row.
            Text(front.name, style = Theme.categoryLarge, color = Theme.font, maxLines = 1)
            // **Both lines keep their place, even while empty.** Name and server info arrive one after the
            // other: the name is there at once, `serverInfo` only after the response. If the header grew
            // past the 56 of the icon, everything below (divider and the row of other accounts) shifted down
            // and looked "loaded late".
            val (row, subline) = if (card.active)
                (server?.first?.takeIf { it.isNotEmpty() } ?: app.serverName.value.orEmpty()) to
                    (server?.second?.takeIf { it.isNotEmpty() }?.let { "${card.kind.shownName} $it" } ?: "")
            else card.host to translated("Antippen zum Wechseln")
            Text(row.ifEmpty { " " }, style = Theme.footnote, color = Theme.fontVeryQuiet, maxLines = 1)
            Text(subline.ifEmpty { " " }, style = Theme.footnote, color = Theme.fontVeryQuiet, maxLines = 1)
        }
    }
    Box(Modifier.fillMaxWidth().height(1.dp).background(Theme.line))
    // The plus on this card adds an account on *this* server: on the connected one the usual sign-in, on a
    // foreign one the intake with its address.
    val add = {
        if (card.active) open(Destination("weiteresKonto", translated("Konto hinzufügen"), "WeiteresKonto"))
        else open(Destination(card.address, translated("Konto hinzufügen"), "ServerAufnahme", role = card.kind.raw))
    }
    if (other.isEmpty()) {
        // Alone on its server: the plus says what it does, as a row like the ones below (`addRow`).
        val label = translated("Weiteres Konto hinzufügen")
        Row(Modifier.fillMaxWidth().heightIn(min = Theme.rowHeight).pressRow(add)
                .semantics(mergeDescendants = true) { contentDescription = label }
                .padding(horizontal = 16.dp, vertical = Theme.rowPadV),
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(14.dp)) {
            Box(Modifier.width(Theme.rowIconWidth), contentAlignment = Alignment.Center) { Symbol(Glyph.Plus, Theme.rowSymbolSize, color = Theme.accent) }
            Text(translated("Konto hinzufügen"), style = Theme.body.copy(fontSize = Theme.rowTitleSize, fontWeight = FontWeight.Medium), color = Theme.font)
        }
        return
    }
    Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState(), flingBehavior = de.paulherter.swiftly.design.parts.rememberSwiftlyFling()).padding(16.dp), horizontalArrangement = Arrangement.spacedBy(14.dp)) {
        other.forEach { k ->
            val frameRect = remember { arrayOf(androidx.compose.ui.geometry.Rect.Zero) }
            Box(Modifier.size(40.dp).onGloballyPositioned { frameRect[0] = it.boundsInRoot() }.tapOn {
                AccountSwitchTransition.start(app, k.identifier, k.name, k.image, frameRect[0], Theme.groupsArea, density, calm)
            }) { ProfileCharacter(k.name, k.image, 40.dp) }
        }
        // A field on `area`, not a dashed circle; the field stays 40, the hit area becomes 44.
        // The row is 40 high with the others and 44 here, as on iPhone the row keeps its height.
        Box(Modifier.size(44.dp).tapOn(add), contentAlignment = Alignment.Center) {
            Box(Modifier.size(40.dp).background(Theme.area, smoothRoundedShape(Theme.corner)), contentAlignment = Alignment.Center) {
                Symbol(Glyph.Plus, 15.dp, color = Theme.font, strength = Strength.Semibold, description = translated("Weiteres Konto hinzufügen"))
            }
        }
    }
}
