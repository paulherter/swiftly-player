package de.paulherter.swiftly

import androidx.activity.compose.BackHandler
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.spring
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.Orientation
import androidx.compose.foundation.gestures.draggable
import androidx.compose.foundation.gestures.rememberDraggableState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.blur
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.zIndex
import androidx.compose.ui.unit.sp
import coil3.compose.AsyncImage
import de.paulherter.swiftly.design.parts.LocalSwiftlyMiniLook
import de.paulherter.swiftly.design.parts.LocalSwiftlyMiniOpenIdentifier
import de.paulherter.swiftly.design.parts.SwiftlyButton
import de.paulherter.swiftly.design.parts.SwiftlyButtonMode
import de.paulherter.swiftly.design.parts.SwiftlyButtonStyle
import de.paulherter.swiftly.design.parts.SwiftlyCloseButton
import de.paulherter.swiftly.design.parts.SwiftlyDevice
import de.paulherter.swiftly.design.parts.SwiftlyMiniApp
import de.paulherter.swiftly.design.parts.SwiftlyMiniLook
import de.paulherter.swiftly.design.parts.SwiftlyMiniPlayer
import de.paulherter.swiftly.design.parts.SwiftlyMiniState
import de.paulherter.swiftly.design.parts.SwiftlyMiniTheme
import de.paulherter.swiftly.design.parts.SwiftlyPlayerPiece
import de.paulherter.swiftly.design.parts.SwiftlyPlayerScrubber
import de.paulherter.swiftly.design.parts.SwiftlyPlayerTimeRow
import de.paulherter.swiftly.design.parts.SwiftlyPlayerTimeText
import de.paulherter.swiftly.design.parts.SwiftlyPlayerTransport
import de.paulherter.swiftly.design.parts.SwiftlyPlayerTransportLabels
import de.paulherter.swiftly.design.parts.SwiftlySheetPhysics
import de.paulherter.swiftly.shared.Symbol
import de.paulherter.swiftly.shared.Theme
import de.paulherter.swiftly.shared.motionReduced
import de.paulherter.swiftly.design.smoothRoundedShape
import de.paulherter.swiftly.shared.translated
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlin.math.max
import kotlin.math.min

/**
 * Playing on another device: the mini player above the tab bar, the same part as the local one in a mode. Cover, title, the device it
 * plays on and play/pause for that device. A tap on the capsule opens [RemoteSheet]; continuing here is the second choice there.
 */
@Composable
fun ElsewhereMini(app: SwiftlyApplication, offering: Offering, modifier: Modifier = Modifier) {
    val live = app.remoteLive.value?.takeIf { it.session == offering.session }
    val paused = app.remoteAsked.value ?: (live?.paused ?: false)
    val look = remember { SwiftlyMiniLook(icon = { name -> { AppIcons(name, de.paulherter.swiftly.design.parts.LocalSwiftlyGlyphSize.current) } }) }
    val scope = rememberCoroutineScope()
    androidx.compose.runtime.CompositionLocalProvider(
        LocalSwiftlyMiniLook provides look, LocalSwiftlyMiniOpenIdentifier provides "elsewhere-mini",
    ) {
        SwiftlyMiniPlayer(
            app = SwiftlyMiniApp.Player, state = if (paused) SwiftlyMiniState.Paused else SwiftlyMiniState.Playing,
            title = offering.series?.takeIf { it.isNotEmpty() } ?: offering.name.ifEmpty { offering.titleLine },
            subtitle = offering.device.orEmpty(),
            toggle = { scope.launch { app.remoteToggle(offering.session, !paused) } },
            // The title's own picture at the capsule's size (iOS `imageURL(for:maxHeight: 120)`): the wide card picture, scaled down to a 32 high
            // cover, aliased its fine detail into a frayed look.
            cover = { posterOf(offering.image, 120)?.let { AsyncImage(it, null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop) } },
            modifier = modifier, device = SwiftlyDevice.Phone,
            deviceGlyph = { Symbol(takeoverIcon(offering.art), de.paulherter.swiftly.design.parts.LocalSwiftlyGlyphSize.current.dp, color = LocalContentColor.current) },
            open = { app.remoteSheet.value = offering.session },
        )
    }
}

/** A wide window's capsule is this wide at most, centred (iOS `ElsewhereMini` in the root overlay). */
private val WideCapsuleWidth = 560.dp

/** The room the capsule takes above the bar (page content keeps this much free while it stands). */
val ElsewhereMiniRoom get() = (SwiftlyMiniTheme.height + SwiftlyMiniTheme.aboveBar).dp

/**
 * The capsule at its place above the bar. It rises out from under the bar's top edge (the box clips what is still below it) and stands
 * over the bar's veil; it sinks back the same way. [bottom]: the bar's height; the capsule stands `aboveBar` over it.
 */
@Composable
fun ElsewhereMiniPlace(app: SwiftlyApplication, shown: Boolean, bottom: androidx.compose.ui.unit.Dp, modifier: Modifier = Modifier, wide: Boolean = false) {
    val offering = app.offerings.value.firstOrNull()
    val kept = remember { arrayOfNulls<Offering>(1) }
    if (offering != null) kept[0] = offering
    val calm = motionReduced()
    val rise = spring<androidx.compose.ui.unit.IntOffset>(dampingRatio = 0.9f, stiffness = 322f)
    Box(modifier.zIndex(2f).padding(bottom = bottom).fillMaxWidth().height(ElsewhereMiniRoom).clipToBounds(), contentAlignment = Alignment.BottomCenter) {
        AnimatedVisibility(
            visible = shown && offering != null,
            modifier = Modifier.fillMaxWidth(),
            enter = if (calm) fadeIn() else slideInVertically(rise) { it + 40 } + fadeIn(),
            exit = if (calm) fadeOut() else slideOutVertically(rise) { it + 40 } + fadeOut(),
        ) {
            kept[0]?.let { o ->
                // On the phone the capsule stands in the tab bar's veil: its glass takes the veil's tone at its height.
                val screenBottom = androidx.compose.ui.platform.LocalWindowInfo.current.containerSize.height.toFloat()
                val drop = with(androidx.compose.ui.platform.LocalDensity.current) { de.paulherter.swiftly.design.SwiftlyTokens.Size.blurBarBottomDrop.dp.toPx() }
                val veil = remember(screenBottom, drop) {
                    de.paulherter.swiftly.design.parts.SwiftlyGlassVeil({ 1f }, { screenBottom + drop }, edge = de.paulherter.swiftly.design.parts.SwiftlyEdge.Bottom)
                }
                androidx.compose.runtime.CompositionLocalProvider(de.paulherter.swiftly.design.parts.LocalSwiftlyGlassVeil provides (if (wide) null else veil)) {
                    // iOS: the capsule at most 560 wide, centred in the area beside the sidebar, the side margin outside it.
                    Box(Modifier.fillMaxWidth().padding(horizontal = SwiftlyMiniTheme.side.dp).padding(bottom = SwiftlyMiniTheme.aboveBar.dp),
                        contentAlignment = Alignment.BottomCenter) {
                        ElsewhereMini(app, o, if (wide) Modifier.widthIn(max = WideCapsuleWidth).fillMaxWidth() else Modifier.fillMaxWidth())
                    }
                }
            }
        }
    }
}

/** While something plays elsewhere: asks that session's state every two seconds (the other side reports a pause at once). */
@Composable
fun RemoteLivePoll(app: SwiftlyApplication) {
    val id = app.offerings.value.firstOrNull()?.session
    LaunchedEffect(id) {
        if (id == null) { app.remoteLive.value = null; return@LaunchedEffect }
        while (true) {
            delay(2000)
            app.offeringsRefresh()
        }
    }
}

/**
 * The player in the state "läuft auf <device>": a sheet from below that is pulled down. The title's picture, the title with where it
 * runs, the X; the middle and the timeline steer the other device; "Hier weiterschauen" is the one clear button, a second choice.
 */
@Composable
fun RemoteSheet(app: SwiftlyApplication) {
    val openId = app.remoteSheet.value
    val kept = remember { arrayOfNulls<Offering>(1) }
    app.offerings.value.firstOrNull { it.session == openId }?.let { kept[0] = it }
    val offering = kept[0] ?: return
    val calm = motionReduced()
    val context = LocalContext.current
    val density = LocalDensity.current
    // Outlives the sheet: "Hier weiterschauen" starts the player after the sheet has gone, when nothing of it is composed any more.
    val lasting = app.applicationRun
    val open = openId != null && app.offerings.value.any { it.session == openId }
    // The session ended on the other side (the list lost it): the sheet goes down with it and the id is dropped.
    LaunchedEffect(open, openId) { if (!open && openId != null) app.remoteSheet.value = null }
    fun close() { app.remoteSheet.value = null }
    // The card from below of the profile and the watchlist, edge to edge: it follows the finger, a release goes on from where it
    // is with the finger's speed, and its top corners are the screen's while it moves.
    PlaceSheet(open, close = { close() }, onGone = { kept[0] = null }, edgeToEdge = true) {
        RemoteSheetContent(app, offering, calm, context, density, lasting, ::close)
    }
}

@Composable
private fun RemoteSheetContent(app: SwiftlyApplication, offering: Offering, calm: Boolean, context: android.content.Context,
                               density: androidx.compose.ui.unit.Density, lasting: kotlinx.coroutines.CoroutineScope, close: () -> Unit) {
    val scope = rememberCoroutineScope()

    val live = app.remoteLive.value?.takeIf { it.session == offering.session }
    val paused = app.remoteAsked.value ?: (live?.paused ?: false)
    val duration = live?.runtime ?: 0.0
    // The position the other side reported and when, so the clock runs between two polls.
    var tick by remember { mutableLongStateOf(System.currentTimeMillis()) }
    LaunchedEffect(Unit) { while (true) { tick = System.currentTimeMillis(); delay(500) } }
    val sample = remember(live) { (live?.spot ?: offering.spot) to System.currentTimeMillis() }
    var held by remember { mutableStateOf<Double?>(null) }
    var jumped by remember { mutableStateOf<Pair<Double, Long>?>(null) }
    val base = jumped?.takeIf { live == null || sample.second < it.second + 2500 } ?: sample
    val position = held ?: min(max(base.first + if (paused) 0.0 else (tick - base.second) / 1000.0, 0.0), if (duration > 0) duration else Double.MAX_VALUE)

    fun jump(to: Double) {
        val target = min(max(to, 0.0), if (duration > 0) duration else to)
        jumped = target to System.currentTimeMillis()
        scope.launch { app.remoteSeek(offering.session, target) }
    }

    Box(Modifier.fillMaxSize()) {
        // The title's picture large and blurred behind the upper part, fading into the ground, darkened.
        Box(Modifier.fillMaxWidth().fillMaxHeight(0.66f)) {
            if (offering.image != null) AsyncImage(offering.image, null, Modifier.fillMaxSize().blur(60.dp).graphicsLayer { alpha = 0.5f }, contentScale = ContentScale.Crop)
            Box(Modifier.fillMaxSize().background(androidx.compose.ui.graphics.Brush.verticalGradient(listOf(Color.Transparent, Theme.reason))))
        }
        Column(Modifier.fillMaxSize().statusBarsPadding().navigationBarsPadding()) {
            Box(Modifier.fillMaxWidth().padding(top = 20.dp), contentAlignment = Alignment.Center) {
                Box(Modifier.width(36.dp).height(5.dp).clip(CircleShape).background(Theme.fontQuiet.copy(alpha = 0.5f)))
            }
            // Wide (tablet): one centred column of sensible width, not a stretched screen (iOS `RemotePlayerScreen`, 520).
            val wide = LocalWide.current
            Column(Modifier.weight(1f).align(Alignment.CenterHorizontally).then(if (wide) Modifier.widthIn(max = 520.dp) else Modifier).fillMaxWidth()) {
            Row(Modifier.fillMaxWidth().padding(start = 20.dp, end = 20.dp, top = 22.dp), verticalAlignment = Alignment.Top) {
                Column(Modifier.weight(1f)) {
                    Text(offering.series?.takeIf { it.isNotEmpty() } ?: offering.name.ifEmpty { offering.titleLine },
                        style = TextStyle(fontFamily = de.paulherter.swiftly.shared.AppFont, fontSize = de.paulherter.swiftly.design.SwiftlyPending.playerHeadSize.sp,
                            fontWeight = FontWeight.SemiBold), color = Theme.font, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    Spacer(Modifier.height(de.paulherter.swiftly.design.SwiftlyPending.playerTitleGap.dp))
                    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                        Symbol(takeoverIcon(offering.art), 13.dp, color = Theme.fontQuiet)
                        // iOS `Theme.small` is the `caption.default` token (13), not Android's `caption.small`.
                        Text(translated("Läuft auf „%@“", offering.device.orEmpty()), style = Theme.caption, color = Theme.fontQuiet, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    }
                }
                SwiftlyCloseButton(translated("Player schließen"), AppIcons, { close() })
            }
            Spacer(Modifier.weight(1f))
            Box(Modifier.fillMaxWidth(), contentAlignment = Alignment.Center) {
                Box(Modifier.heightIn(max = if (wide) 420.dp else 320.dp).aspectRatio(2f / 3f)
                    .shadow(24.dp, smoothRoundedShape(Theme.cornerArea), ambientColor = Color.Black, spotColor = Color.Black)
                    .clip(smoothRoundedShape(Theme.cornerArea)).background(Theme.area)) {
                    val poster = offering.poster ?: remember(offering.image) { posterOf(offering.image) }
                    if (poster != null) AsyncImage(poster, null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop)
                }
            }
            Spacer(Modifier.weight(1f))
            val back = app.settings.backSeconds
            val forward = app.settings.forwardSeconds
            Box(Modifier.fillMaxWidth(), contentAlignment = Alignment.Center) {
                SwiftlyPlayerTransport(
                    compact = true, running = !paused,
                    backSymbol = "gobackward", backSeconds = back, forwardSymbol = "goforward", forwardSeconds = forward,
                    tickBack = 0, tickForward = 0,
                    labels = SwiftlyPlayerTransportLabels(translated("%lld Sekunden zurück", back), translated("Anhalten"), translated("Abspielen"),
                        translated("%lld Sekunden vor", forward)),
                    icon = AppIcons, device = SwiftlyDevice.Phone,
                    onBack = { jump(position - back) },
                    onToggle = { scope.launch { app.remoteToggle(offering.session, !paused) } },
                    onForward = { jump(position + forward) },
                )
            }
            Spacer(Modifier.weight(1f))
            Column(Modifier.fillMaxWidth().padding(horizontal = 20.dp).padding(bottom = 16.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                val until = max(duration, 1.0)
                SwiftlyPlayerTimeRow(
                    elapsed = timeText(position), held = held != null, share = (position / until).coerceIn(0.0, 1.0),
                    previewImage = null, chapterName = "", previewTime = timeText(position),
                    device = SwiftlyDevice.Phone,
                    remaining = { SwiftlyPlayerTimeText("−" + timeText(max(duration - position, 0.0))) },
                    scrubber = {
                        SwiftlyPlayerScrubber(
                            position = held ?: position, onPosition = { held = it }, duration = until, notches = emptyList(),
                            hitTop = 0f, label = translated("Abspielstelle"), spokenValue = timeText(position),
                            pieces = { _ -> listOf(SwiftlyPlayerPiece(0.0, until)) },
                            snap = { _, _ -> null },
                            onActive = { on -> if (!on) { held?.let { jump(it) }; held = null } },
                            accent = Theme.accent, device = SwiftlyDevice.Phone,
                        )
                    },
                )
                SwiftlyButton(
                    translated("Hier weiterschauen"), SwiftlyButtonStyle(SwiftlyButtonMode.Primary, look = AppLogin.buttons),
                    onClick = {
                        close()
                        lasting.launch {
                            // After the sheet has gone back, so the player does not open under a closing sheet.
                            delay(600)
                            hereContinueWatching(app, context, offering, Offset.Zero, density.density, calm)
                        }
                    },
                    Modifier.fillMaxWidth().semantics { contentDescription = translated("Hier weiterschauen") },
                    glyph = { Symbol(takeoverIcon("telefon"), 18.dp, color = LocalContentColor.current) },
                )
            }
            }
        }
    }
}

/** The title's own picture in portrait, from the card picture's address (same server, same key): `/Images/Primary` instead of the card's kind. */
private fun posterOf(card: String?, maxHeight: Int = 900): String? {
    if (card == null) return null
    val uri = runCatching { android.net.Uri.parse(card) }.getOrNull() ?: return card
    val path = uri.path ?: return card
    val at = path.indexOf("/Images/")
    if (at < 0) return card
    val kept = uri.queryParameterNames.filter { it !in setOf("tag", "maxWidth", "maxHeight", "fillWidth", "fillHeight", "quality") }
    val b = uri.buildUpon().path(path.substring(0, at) + "/Images/Primary").clearQuery()
    kept.forEach { k -> b.appendQueryParameter(k, uri.getQueryParameter(k)) }
    b.appendQueryParameter("maxHeight", maxHeight.toString())
    return b.build().toString()
}
