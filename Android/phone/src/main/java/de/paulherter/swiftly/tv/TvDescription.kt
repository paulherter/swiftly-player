package de.paulherter.swiftly.tv

import androidx.activity.compose.BackHandler
import androidx.compose.animation.core.Animatable
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.background
import androidx.compose.foundation.focusGroup
import androidx.compose.foundation.focusable
import androidx.compose.foundation.gestures.BringIntoViewSpec
import androidx.compose.foundation.gestures.LocalBringIntoViewSpec
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.ExperimentalComposeUiApi
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusProperties
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.RectangleShape
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.unit.dp
import de.paulherter.swiftly.design.parts.SwiftlyGlass
import de.paulherter.swiftly.shared.Theme
import kotlinx.coroutines.delay
import java.text.BreakIterator

/** The motion role `reveal` of tvOS: content that arrives fades in over this time. */
internal const val TV_REVEAL_MS = 240

/** The longest part of a paragraph; a longer one is split at sentence ends, so every part fits the screen and can take focus. */
private const val DESCRIPTION_PART = 600

/** The description in the parts the full view shows (tvOS `DescriptionFullView.paragraphs`). */
internal fun descriptionParts(text: String, limit: Int = DESCRIPTION_PART): List<String> =
    text.split('\n').filter { it.isNotEmpty() }.flatMap { paragraph ->
        if (paragraph.length <= limit) return@flatMap listOf(paragraph)
        val ends = BreakIterator.getSentenceInstance().apply { setText(paragraph) }
        val parts = ArrayList<String>()
        val current = StringBuilder()
        var from = ends.first()
        var to = ends.next()
        while (to != BreakIterator.DONE) {
            if (current.isNotEmpty() && current.length + (to - from) > limit) { parts += current.toString().trim(); current.clear() }
            current.append(paragraph, from, to)
            from = to
            to = ends.next()
        }
        if (current.isNotEmpty()) parts += current.toString().trim()
        parts
    }

/** Moves only as far as the focused part needs, not to the TV's 30 % pivot. */
@OptIn(ExperimentalFoundationApi::class)
private object TvWholeInView : BringIntoViewSpec

/**
 * **The whole description over the page** (tvOS `DescriptionFullView`), opened from "Beschreibung" in the "..." menu when the header had to cut it.
 * Full-screen glass, a 72 % dark, the uncut title and the text in parts that take focus one after the other. Back closes, and the focus
 * goes back to the button that opened it.
 */
@OptIn(ExperimentalComposeUiApi::class, ExperimentalFoundationApi::class)
@Composable
internal fun TvDescriptionFull(title: String, text: String, close: () -> Unit) {
    val parts = remember(text) { descriptionParts(text) }
    val first = remember { FocusRequester() }
    /** Opens the locked exit just for handing the focus back. */
    val leaving = remember { booleanArrayOf(false) }
    val done = { leaving[0] = true; FocusRemember.backGive(); close() }
    BackHandler(onBack = done)
    LaunchedEffect(Unit) { delay(TvTheme.focusDeadline); runCatching { first.requestFocus() } }
    val shown = remember { Animatable(0f) }
    val fade = tvTween<Float>(TV_REVEAL_MS)
    LaunchedEffect(Unit) { shown.animateTo(1f, fade) }
    Box(Modifier.fillMaxSize().graphicsLayer { alpha = shown.value }
            .focusProperties { exit = { if (leaving[0]) FocusRequester.Default else FocusRequester.Cancel } }.focusGroup(),
        contentAlignment = Alignment.TopCenter) {
        Box(Modifier.fillMaxSize().tvGlass(SwiftlyGlass.Level.Vollbild, RectangleShape))
        Box(Modifier.fillMaxSize().background(Color.Black.copy(alpha = 0.72f)))
        Column(Modifier.width(TvTheme.detailWidth).fillMaxHeight().padding(top = TvTheme.contentTop)) {
            Text(title, style = TvTheme.rail, color = Theme.fontText)
            CompositionLocalProvider(LocalBringIntoViewSpec provides TvWholeInView) {
                Column(Modifier.padding(top = tvDp(40f)).weight(1f).verticalScroll(rememberScrollState()).padding(bottom = 40.dp),
                       verticalArrangement = Arrangement.spacedBy(tvDp(16f))) {
                    parts.forEachIndexed { i, part ->
                        var lit by remember { mutableStateOf(false) }
                        Text(part, style = TvTheme.flowText, color = if (lit) Theme.fontText else Theme.fontQuiet,
                             modifier = Modifier.fillMaxWidth().then(if (i == 0) Modifier.focusRequester(first) else Modifier)
                                 .onFocusChanged { lit = it.isFocused }.focusable())
                    }
                }
            }
        }
    }
}
