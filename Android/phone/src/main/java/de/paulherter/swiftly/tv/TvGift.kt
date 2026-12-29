package de.paulherter.swiftly.tv

import android.content.Context
import androidx.activity.compose.BackHandler
import androidx.compose.animation.core.Animatable
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.focusGroup
import androidx.compose.foundation.focusable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.ExperimentalComposeUiApi
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusProperties
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import de.paulherter.swiftly.SwiftlyApplication
import de.paulherter.swiftly.design.SwiftlyMotion
import de.paulherter.swiftly.design.SwiftlyTokens
import de.paulherter.swiftly.shared.Theme
import de.paulherter.swiftly.shared.motionReduced
import de.paulherter.swiftly.shared.translated
import de.paulherter.swiftly.support.LookTileView
import de.paulherter.swiftly.support.Looks
import kotlinx.coroutines.delay

/** How long the picked-up look stays on screen before the looks page follows (tvOS `giftClaimMs`). */
private const val GIFT_CLAIM_MS = 900L

/** "Hol ihn dir": the app turns to the look at once, its icon grows for a moment, then the looks page opens. With "Reduce motion" it opens at once. */
internal fun tvGiftGrab(app: SwiftlyApplication, lookId: String, context: Context, calm: Boolean) {
    app.looks.claim(lookId, context)
    if (calm) { app.looks.tvGift.value = null; tvLooksOpen(app) }
    else app.looks.tvGift.value = Looks.TvGiftStage(lookId, claiming = true)
}

/** The gift page and its pick-up (`TVGiftOffer`, `TVGiftClaiming` in `TVLooks.swift`), every tvOS point halved. */
@OptIn(ExperimentalComposeUiApi::class)
@Composable
internal fun TvGiftLayer(app: SwiftlyApplication) {
    val stage = app.looks.tvGift.value ?: return
    val origin = remember { FocusRemember.lastOne }
    val sharing = remember { booleanArrayOf(false) }
    val close = {
        sharing[0] = true
        FocusRemember.lastOne = origin
        app.looks.tvGift.value = null
    }
    // The pick-up leads to the looks page, which hands the focus back to where it was before the gift.
    val land = {
        sharing[0] = true
        FocusRemember.lastOne = origin
        app.looks.tvGift.value = null
        tvLooksOpen(app)
    }
    var inside by remember { mutableStateOf(false) }
    BackHandler { if (stage.claiming) land() else close() }
    Box(Modifier.fillMaxSize().background(Theme.reason).onFocusChanged { inside = it.hasFocus }
            .focusProperties { exit = { if (sharing[0]) FocusRequester.Default else FocusRequester.Cancel } }.focusGroup(),
        contentAlignment = Alignment.Center) {
        TvGlow(app, Modifier.align(Alignment.TopCenter), strength = tvSoftGlow(app))
        TvWindowContent(app) {
            val look = app.looks.info(stage.lookId)
            if (stage.claiming) TvGiftClaiming(app, look, { inside }, land) else TvGiftOffer(app, look, { inside }, close)
        }
    }
}

@Composable
private fun TvGiftOffer(app: SwiftlyApplication, look: Looks.LookInfo, inside: () -> Boolean, close: () -> Unit) {
    val context = LocalContext.current
    val calm = motionReduced()
    val first = remember { FocusRequester() }
    TvHoldFocus(first, inside)
    val space = SwiftlyTokens.TV.Spacing
    Column(horizontalAlignment = Alignment.CenterHorizontally) {
        LookTileView(app.looks.tileIcon(look), tvDp(200f))
        Text(translated(if (look.season?.id == "winter") "Ein Look für dich ❄️" else "Ein Look für dich 🎃"), style = TvTheme.titleLarge, color = Theme.fontText,
             modifier = Modifier.padding(top = tvDp(space.lg)).semantics { heading() })
        Text(translated("Danke, dass du Swiftly benutzt. %@ ist ein Geschenk an alle.", look.name), style = TvTheme.body, color = Theme.fontQuiet,
             textAlign = TextAlign.Center, modifier = Modifier.padding(top = tvDp(space.sm)).widthIn(max = tvDp(1100f)))
        Text(app.looks.seasonNotice(look) ?: translated("Bleibt für immer in deiner Sammlung."), style = TvTheme.small, color = Theme.fontVeryQuiet,
             modifier = Modifier.padding(top = tvDp(space.xs)))
        Row(Modifier.padding(top = tvDp(space.xl) + tvDp(space.xs)).focusGroup(), horizontalArrangement = Arrangement.spacedBy(tvDp(space.md))) {
            TvButton(translated("Hol ihn dir"), modifier = Modifier.focusRequester(first)) { tvGiftGrab(app, look.id, context, calm) }
            TvButton(translated("Nicht jetzt"), perform = close)
        }
    }
}

/** The icon grows and a thin ring runs out; the app already wears the look. */
@Composable
private fun TvGiftClaiming(app: SwiftlyApplication, look: Looks.LookInfo, inside: () -> Boolean, land: () -> Unit) {
    val ring = remember { Animatable(0f) }
    val spot = remember { FocusRequester() }
    val label = translated("%@ gehört dir.", look.name)
    LaunchedEffect(Unit) { runCatching { spot.requestFocus() }; ring.animateTo(1f, SwiftlyMotion.spec(SwiftlyMotion.Role.Emphasized)) }
    TvHoldFocus(spot, inside)
    LaunchedEffect(Unit) { delay(GIFT_CLAIM_MS); land() }
    // Holds the focus while there is nothing to press, so no key reaches the page below.
    Box(Modifier.focusRequester(spot).focusable().semantics { contentDescription = label }, contentAlignment = Alignment.Center) {
        Box(Modifier.size(tvDp(260f)).graphicsLayer { val s = 0.8f + 1.1f * ring.value; scaleX = s; scaleY = s; alpha = 0.8f * (1f - ring.value).coerceIn(0f, 1f) }
                .border(tvDp(3f), Theme.accent, CircleShape))
        LookTileView(app.looks.tileIcon(look), tvDp(240f), Modifier.graphicsLayer { val s = 0.8f + 0.2f * ring.value; scaleX = s; scaleY = s })
    }
}
