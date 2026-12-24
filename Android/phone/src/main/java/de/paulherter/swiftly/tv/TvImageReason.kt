package de.paulherter.swiftly.tv

import androidx.compose.animation.core.Animatable
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.unit.dp
import de.paulherter.swiftly.Mood
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.platform.LocalContext
import de.paulherter.swiftly.ImageColorArea
import de.paulherter.swiftly.ImageTone
import de.paulherter.swiftly.Noise
import de.paulherter.swiftly.design.SwiftlyTokens
import de.paulherter.swiftly.shared.Motion
import de.paulherter.swiftly.shared.motionReduced
import de.paulherter.swiftly.shared.Theme

/**
 * Mirrors `ImageReason` in `Sources/tvOS/TVImageReason.swift`: tints the background of a whole page after
 * its backdrop. Insert at the very back of the page (see `TvMain.kt`: `Theme.reason` already lies behind
 * the whole app, `TvImageReason` belongs above it, under all page content).
 *
 * **The math lives in the package** (`AvComputation`, via `ImageTone` in `ImageColor.kt`): tones from the
 * image and the color at every point, brightest at the top right of the backdrop. The core samples the
 * same color that tvOS draws as `MeshGradient`, and the image is scaled up bilinearly.
 *
 * `image` is the same URL that `Backdrop(image, …)` draws.
 */
@Composable
fun TvImageReason(image: String?, modifier: Modifier = Modifier) {
    val context = LocalContext.current

    // Start value from memory, not from nothing, so this page shows the tone in the first frame when
    // another call (e.g. the home page) already knows it.
    var now by remember { mutableStateOf(image?.let { ImageTone.remembered(it) } ?: emptyList()) }
    var before by remember { mutableStateOf<List<Double>?>(null) }
    val coverage = remember { Animatable(1f) }
    val calm = motionReduced()

    // **Only something really new fades**, like `ImageReason.body` (`.task(id: url)`): if the tone is
    // already remembered it is set without animation; computed it washes over with the package's slow
    // colour fade (`motion.glow-fade`), like every other tint of the app.
    LaunchedEffect(image) {
        val remembered = image?.let { ImageTone.remembered(it) }
        val new = when {
            image == null -> emptyList()
            remembered != null -> remembered
            else -> ImageTone.tones(context, image)
        }
        if (new == now && before == null) return@LaunchedEffect
        if (remembered != null) {
            before = null; now = new; coverage.snapTo(1f)
            return@LaunchedEffect
        }
        // **The first tint of a page appears at once.** With nothing to blend from, the fade ran from the bare background to the
        // tint on every cold open: a glow washing over the whole picture. Only a change of tint (another picture) fades.
        if (now.isEmpty()) { before = null; now = new; coverage.snapTo(1f); return@LaunchedEffect }
        before = now; now = new
        coverage.snapTo(0f)
        coverage.animateTo(1f, if (calm) Motion.fadeReduced() else SwiftlyTokens.Motion.glowFade.spec())
        before = null
    }

    Box(modifier.fillMaxSize()) {
        before?.let { ReasonArea(it) }
        Box(Modifier.fillMaxSize().graphicsLayer { alpha = coverage.value }) { ReasonArea(now) }
    }
}

/**
 * The page background as tvOS lays it under every title page and Start (`ImageReason(title:)` -> `SwiftlyPageBackdrop` with
 * `MoodReason.network(tones, since: heroHeightDetail, fuller: true)`): the picture's colour over the header zone, then a run-out of
 * 1300 pt into the ground (`Theme.reason`), so the page stays nearly black below the hero and the colour gathers at the top.
 * The mesh is the classic title colour, computed in the core in points (dp x 2) and stretched over `since + runOut`.
 * Without tones plain `Theme.reason`.
 */
@Composable
private fun ReasonArea(state: List<Double>) {
    val since = TvTheme.heroHeightDetail.value * 2.0
    val area = remember(state) {
        ImageColorArea.classicMesh(state, 96, since + Mood.RunOut, since + Mood.ColorHeight, since, Mood.RunOut, fuller = true)
    }
    Canvas(Modifier.fillMaxSize().clipToBounds()) {
        if (area == null) { drawRect(Theme.reason); return@Canvas }
        drawRect(Theme.reason)
        val total = ((since + Mood.RunOut) / 2.0).dp.toPx()
        area.draw(this, size.width, total)
        // The last bit against banding; see `Noise`/`ImageTone.noise`.
        Noise.draw(this, size.width, total)
    }
}
