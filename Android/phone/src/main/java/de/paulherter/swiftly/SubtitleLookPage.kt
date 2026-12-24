package de.paulherter.swiftly

import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import de.paulherter.swiftly.design.parts.LocalSwiftlySheetLook
import de.paulherter.swiftly.design.parts.SwiftlyActionListMenu
import de.paulherter.swiftly.design.parts.SwiftlyMenuEntry
import de.paulherter.swiftly.design.parts.SwiftlyRegisterPageHaze
import de.paulherter.swiftly.design.parts.SwiftlyRow
import de.paulherter.swiftly.design.parts.SwiftlyRowMode
import de.paulherter.swiftly.design.parts.SwiftlySegmented
import de.paulherter.swiftly.design.parts.SwiftlySegmentedItem
import de.paulherter.swiftly.design.parts.SwiftlySegmentedRules
import de.paulherter.swiftly.design.SwiftlyPending
import de.paulherter.swiftly.design.SwiftlyTokens
import de.paulherter.swiftly.shared.Glyph
import de.paulherter.swiftly.shared.Motion
import de.paulherter.swiftly.shared.Theme
import de.paulherter.swiftly.design.smoothRoundedShape
import de.paulherter.swiftly.shared.translated
import dev.chrisbanes.haze.hazeSource
import dev.chrisbanes.haze.rememberHazeState
import kotlinx.coroutines.delay

/**
 * **Playback -> "Aussehen der Untertitel" (phone).** The look of text subtitles on one page with a
 * picture that shows it; mirrors `SubtitleLookView` on iPhone.
 *
 * Narrow: the picture stands still at the top and the rows scroll below it. Wide (a tablet): two
 * columns, picture left, rows right. Every tap is written to `Settings.subtitleLook` at once; the
 * player takes it when it builds its library (`PlayerPage`).
 */
@Composable
fun SubtitleLookPage(app: SwiftlyApplication, back: () -> Unit) {
    val e = app.settings
    val look = e.subtitleLook
    val facts = SubtitleFacts.of(look, app.isTv)
    val jerk = rememberJerk()
    // The look before "Reset", for the strip's "Undo" (4 seconds).
    var undo by remember { mutableStateOf<String?>(null) }
    LaunchedEffect(undo) { if (undo != null) { delay(4000); undo = null } }

    // Every tap builds on the look as it is NOW (`e.subtitleLook` is read when the tap happens), never on the
    // `look` of the composition that created the callback: a second tap before the page recomposed lost the first.
    val editor = remember(app) { SubtitleLookEditor({ app.settings.subtitleLook }, { app.settings.subtitleLook = it; app.qualityReport() },
        KernRules::subtitleLookNormalise, KernRules::subtitleLookChange) }
    fun set(field: String, value: String) = editor.set(field, value)
    fun reset() {
        if (facts.standard) return
        jerk(Jerk.Lightweight)
        // The file switch is part of the look and goes back with it (spec section 3).
        undo = editor.reset(KernRules.subtitleLookStandard())
    }
    fun store(next: String) = editor.store(next)

    // The picture height the player's text is sized against: the short side of the screen.
    val metrics = LocalContext.current.resources.displayMetrics
    val previewHeight = (minOf(metrics.widthPixels, metrics.heightPixels) / metrics.density).dp

    // Nothing is reset without this question (iPhone `resetAsk`).
    var resetAsked by remember { mutableStateOf(false) }
    CompositionLocalProvider(LocalSwiftlySheetLook provides appSheetLook()) {
        SwiftlyActionListMenu(resetAsked, { resetAsked = false }, translated("Untertitel-Aussehen zurücksetzen?"), subtitleResetEntries(::reset))
    }

    // The page is the blur source of the sheets over it, its ground included: without one their rows let the page's text shine through.
    val haze = rememberHazeState()
    SwiftlyRegisterPageHaze(haze)
    Box(Modifier.fillMaxSize().hazeSource(haze).background(Theme.reason)) {
        BoxWithConstraints(Modifier.fillMaxSize()) {
            val wide = maxWidth >= 700.dp
            Column(Modifier.fillMaxSize()) {
                SubpageHeader(translated("Untertitel"), back, bottom = if (wide) 18.dp else 8.dp)
                if (wide) {
                    // Picture and rows share the width; the picture's half keeps between 420 and 640 (the iPad's `HStack`).
                    val gap = (SwiftlyTokens.Spacing.xl + SwiftlyTokens.Spacing.xs).dp
                    val picture = ((this@BoxWithConstraints.maxWidth - gap) / 2 - Theme.edgeSpacing)
                        .coerceIn(SwiftlyTokens.Size.formWidth.dp, SwiftlyPending.subtitleLookMaxWidth.dp)
                    Row(Modifier.fillMaxSize(), horizontalArrangement = Arrangement.spacedBy(gap)) {
                        Column(Modifier.padding(start = Theme.edgeSpacing).width(picture),
                               verticalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.sm.dp)) {
                            SubtitlePreview(facts, previewHeight, cornerRadius = Theme.cornerArea)
                            Footer(translated("Gilt für Untertitel aus Text. Die von Blu-rays sind Bilder und bleiben, wie sie sind."), indent = 0.dp, top = 0.dp)
                        }
                        Rows(app, facts, wide = true, ::set, { resetAsked = true }, Modifier.weight(1f))
                    }
                } else {
                    Box(Modifier.padding(horizontal = Theme.edgeSpacing)) {
                        SubtitlePreview(facts, previewHeight, cornerRadius = Theme.cornerArea)
                    }
                    Rows(app, facts, wide = false, ::set, { resetAsked = true }, Modifier.weight(1f))
                }
            }
        }
        // "Reset" and "Undo" for 4 seconds, after the question was answered with yes.
        Box(Modifier.align(Alignment.BottomCenter).navigationBarsPadding()) {
            de.paulherter.swiftly.design.SwiftlyVisibility(undo != null,
                enter = slideInVertically(Motion.change()) { it } + fadeIn(Motion.change()),
                exit = slideOutVertically(Motion.change()) { it } + fadeOut(Motion.change())) {
                Row(Modifier.padding(horizontal = Theme.edgeSpacing).padding(bottom = SwiftlyTokens.Spacing.md.dp).fillMaxWidth().heightIn(min = SwiftlyPending.undoCardHeight.dp)
                        .clip(smoothRoundedShape(Theme.cornerCard)).background(Theme.area).padding(horizontal = 16.dp),
                    verticalAlignment = Alignment.CenterVertically) {
                    Text(translated("Zurückgesetzt"), style = Theme.listTitle.copy(fontSize = 15.sp, fontWeight = FontWeight.SemiBold), color = Theme.font)
                    Box(Modifier.weight(1f))
                    Box(Modifier.heightIn(min = 44.dp).clickable(remember { MutableInteractionSource() }, null) {
                        undo?.let { before -> store(before); undo = null }
                    }, contentAlignment = Alignment.Center) {
                        Text(translated("Rückgängig"), style = Theme.listTitle.copy(fontSize = 15.sp, fontWeight = FontWeight.Normal), color = Theme.fontQuiet)
                    }
                }
            }
        }
    }
}

@Composable
private fun Rows(app: SwiftlyApplication, facts: SubtitleFacts, wide: Boolean,
                 set: (String, String) -> Unit, askReset: () -> Unit, modifier: Modifier) {
    fun sheet(title: String, entries: List<Choice>, selected: String, select: (String) -> Unit) {
        app.sheet.value = SheetRequest(title, entries, selected, select = select)
    }
    Box(modifier) {
        Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState(), flingBehavior = de.paulherter.swiftly.design.parts.rememberSwiftlyFling()).navigationBarsPadding().padding(bottom = 80.dp)) {
            SettingGroup(translated("Aussehen")) {
                // One row that shows its value and opens the choice sheet from the bottom, like "Qualität" on the playback page.
                MenuRow(Glyph.TextOutline, translated("Stil"), subtitleStyleName(facts.style)) {
                    sheet(translated("Stil"), SubtitleSteps.styles.map { Choice(it, subtitleStyleName(it)) }, facts.style) { set("style", it) }
                }
                if (facts.style == "own") {
                    SegmentRow(Glyph.SizeText, translated("Größe"), SubtitleSteps.sizes, facts.size, 48.dp, ::subtitleSizeName,
                               { set("size", it) }) { word -> GlyphLetter(subtitleGlyphSize(word).sp, null) }
                    SegmentRow(Glyph.Palette, translated("Farbe"), SubtitleSteps.colours, facts.colour, 48.dp, ::subtitleColourName,
                               { set("colour", it) }) { word -> GlyphLetter(SwiftlyTokens.TypeScale.headingCategory.size.sp, SubtitleFacts.of(KernRules.subtitleLookChange("", "colour", word), app.isTv).color) }
                    SegmentRow(Glyph.TextBox, translated("Rand"), SubtitleSteps.outlines, facts.outline, 70.dp, ::subtitleOutlineName,
                               { set("outline", it) }, words = true) { word -> SegmentWord(subtitleOutlineName(word)) }
                    ChoiceRow(Glyph.Shadow, translated("Schatten"), an = facts.shadow) { set("shadow", it.toString()) }
                    ChoiceRow(Glyph.FillBackgroundFilled, translated("Dunkler Hintergrund"), an = facts.background) { set("background", it.toString()) }
                } else {
                    // The system's own caption look (Settings > Accessibility > Caption preferences), read when the captions are drawn.
                    val context = LocalContext.current
                    ProfileRow(Glyph.Gear, translated("Systemeinstellungen"), trailing = Trailing.External) {
                        runCatching { context.startActivity(android.content.Intent(android.provider.Settings.ACTION_CAPTIONING_SETTINGS)
                            .addFlags(android.content.Intent.FLAG_ACTIVITY_NEW_TASK)) }
                    }
                }
                SegmentRow(Glyph.AlignBottom, translated("Position"), SubtitleSteps.positions, facts.position, 70.dp, ::subtitlePositionName,
                           { set("position", it) }, words = true) { word -> SegmentWord(subtitlePositionName(word)) }
            }
            if (!wide) Footer(translated("Gilt für Untertitel aus Text. Die von Blu-rays sind Bilder und bleiben, wie sie sind."), indent = Theme.edgeSpacing)
            SettingGroup(translated("Aufwendige Untertitel")) {
                // Plex draws every subtitle from its file; there is nothing to choose.
                val adjustable = app.rk.subtitleFileStyleAdjustable()
                val file = facts.keepFileStyle || !adjustable
                MenuRow(Glyph.Document, translated("Gestaltung"), translated(if (file) "Aus der Datei" else "Immer mein Stil"), dimmed = !adjustable) {
                    sheet(translated("Gestaltung"), listOf(Choice("true", translated("Aus der Datei")), Choice("false", translated("Immer mein Stil"))), file.toString()) {
                        set("keepFileStyle", it)
                    }
                }
            }
            Box(Modifier.padding(top = SwiftlyTokens.Spacing.xl.dp)) {
                CardView {
                    // `SwiftlyRow(.action, ..., dimmed: locked)`: dimmed it is no button.
                    SwiftlyRow(SwiftlyRowMode.Action, translated("Zurücksetzen"), icon = AppRow.icon(Glyph.Ruecksetzen),
                               dimmed = facts.standard, look = AppRow.look, action = askReset)
                }
            }
        }
        // The ground runs out under the picture: no line, no glass (spec section 2).
        Box(Modifier.fillMaxWidth().height(SwiftlyPending.lookFadeHeight.dp).background(Brush.verticalGradient(listOf(Theme.reason, Theme.reason.copy(alpha = 0f)))))
    }
}

/** The answers of the question before a reset, as on the iPhone (`role: .destructive`, no glyph): the look goes back only after a yes. */
internal fun subtitleResetEntries(reset: () -> Unit): List<SwiftlyMenuEntry> =
    listOf(SwiftlyMenuEntry(translated("Zurücksetzen"), destructive = true, action = reset))

/** A row that shows its value and opens a choice sheet from the bottom: `menuRow` on the iPhone (value, up-down caret). */
@Composable
private fun MenuRow(symbol: Glyph, title: String, value: String, dimmed: Boolean = false, open: () -> Unit) {
    SwiftlyRow(SwiftlyRowMode.Value, title, icon = AppRow.icon(symbol), value = value, dimmed = dimmed,
               trailingIcon = AppRow.glyph("chevron.up.chevron.down"), look = AppRow.look, action = if (dimmed) null else open)
}

/** The "A" of a size or a colour; without a colour it takes the segment's own. */
@Composable
private fun GlyphLetter(size: androidx.compose.ui.unit.TextUnit, color: Color?) {
    Text("A", style = Theme.listTitle.copy(fontSize = size, fontWeight = FontWeight.SemiBold), color = color ?: LocalContentColor.current)
}

/** A word in the segment's own type and colour. */
@Composable
private fun SegmentWord(text: String) { Text(text, maxLines = 1, overflow = TextOverflow.Clip) }

/**
 * One row with segments: title left, segments right; when they do not fit side by side (large system
 * type) the segments go below, full width (`segmentRow` on iPhone).
 */
@Composable
private fun SegmentRow(symbol: Glyph, title: String, options: List<String>, value: String, least: Dp,
                       name: (String) -> String, choose: (String) -> Unit, words: Boolean = false,
                       label: @Composable (String) -> Unit) {
    val measurer = androidx.compose.ui.text.rememberTextMeasurer()
    val density = LocalDensity.current
    // A segment is as wide as the longest word asks for ("Обычный"), so no word loses its end.
    val wordStyle = de.paulherter.swiftly.design.parts.partText(SwiftlyTokens.TypeScale.labelGroup)
    val each = if (!words) least else SegmentRowFit.each(least, options.maxOf { option ->
        with(density) { measurer.measure(name(option), wordStyle, maxLines = 1, softWrap = false).size.width.toDp() }
    })
    val strip = @Composable {
        SwiftlySegmented(options.map { option -> SwiftlySegmentedItem(option, name(option)) { label(option) } }, value, choose,
                         group = title, segmentWidth = each.value, onCard = true)
    }
    val titleStyle = Theme.listTitle.copy(fontSize = Theme.rowTitleSize, fontWeight = FontWeight.Medium)
    BoxWithConstraints(Modifier.fillMaxWidth()) {
        // The title never wraps ("Outlin / e"): when it does not fit beside the segments in one line, the
        // segments go below, full width. Large system type does the same.
        val titleDp = with(density) { measurer.measure(title, titleStyle, maxLines = 1, softWrap = false).size.width.toDp() }
        val stacked = density.fontScale > 1.3f || SegmentRowFit.stacks(titleDp, maxWidth, each * options.size + (SwiftlySegmentedRules.inset * 2).dp)
        if (stacked) {
            Column(verticalArrangement = Arrangement.spacedBy((-SwiftlyPending.rowStripLift).dp)) {
                SwiftlyRow(SwiftlyRowMode.Value, title, icon = AppRow.icon(symbol), look = AppRow.look)
                Box(Modifier.fillMaxWidth().padding(horizontal = Theme.edgeSpacing).padding(bottom = SwiftlyTokens.Spacing.sm.dp), contentAlignment = Alignment.Center) { strip() }
            }
        } else {
            SwiftlyRow(SwiftlyRowMode.Value, title, icon = AppRow.icon(symbol), look = AppRow.look) { strip() }
        }
    }
}

/** Whether a title fits in one line beside the segment strip. `row` is the card's width; inside it `RowsLayout` takes edge, icon, two 14 dp gaps. */
object SegmentRowFit {
    /** The width of one segment: the usual one, or what its longest word and the space beside it need (a dp over, for the rounding). */
    fun each(least: Dp, word: Dp): Dp = maxOf(least, word + (SwiftlyTokens.Size.segmentPad * 2).dp + 1.dp)

    fun stacks(title: Dp, row: Dp, strip: Dp): Boolean {
        val free = row - Theme.edgeSpacing * 2 - Theme.rowIconWidth - 14.dp * 2 - strip
        return title > free
    }
}

/**
 * The writes of the look page. Reads the current look at call time, so a tap always builds on the latest look
 * (tests: `SubtitleLookEditorTest`).
 */
class SubtitleLookEditor(
    private val read: () -> String,
    private val write: (String) -> Unit,
    private val normalise: (String) -> String,
    private val change: (String, String, String) -> String,
) {
    fun store(next: String) = write(normalise(next))

    fun set(field: String, value: String) {
        val now = read()
        val next = change(now, field, value)
        if (next != normalise(now)) store(next)
    }

    /** Stores [standard]; returns the look before, for "Undo". */
    fun reset(standard: String): String {
        val before = normalise(read())
        store(standard)
        return before
    }
}
