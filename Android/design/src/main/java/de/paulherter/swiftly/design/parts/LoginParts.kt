// Twin of Parts/LoginParts.swift: the sign-in family: server card, code and PIN cells, the welcome's kind tiles, the person
// (avatar and name), the title block, the quiet text lines and the question dialog. Model-free: marks, texts and colours go in,
// taps come out. The device picks the size (`Tv` is the phone set at ten feet).
//
// iOS -> Android: `Text` / `Image` / `AnyView` arguments become strings and composable slots (the app draws its brand marks and
// icons; the package never redraws a mark). `AsyncImage(url)` has no twin without an image loader, so the avatar and the person
// take the picture as a slot (`image`) that the app fills with its own loader. `LazyVGrid(.adaptive)` becomes [SwiftlyPeople]'s own
// column layout (not lazy: a profile list is short and sits inside the page's scroll). The overloaded `SwiftlyPerson(add:)` is
// [SwiftlyAddPerson]. `accessibilityAddTraits(.isModal)` has no Compose twin: the dialog's scrim takes every touch instead.
package de.paulherter.swiftly.design.parts

import de.paulherter.swiftly.design.smoothRoundedShape
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.CubicBezierEasing
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.wrapContentSize
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.text.BasicText
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.composed
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.testTag
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import de.paulherter.swiftly.design.LocalReduceMotion
import de.paulherter.swiftly.design.SwiftlyCorner
import de.paulherter.swiftly.design.SwiftlyTokens
import de.paulherter.swiftly.design.TypeToken
import de.paulherter.swiftly.design.TypeWeight
import kotlin.math.PI
import kotlin.math.max
import kotlin.math.min
import kotlin.math.sin

// MARK: Values no token names yet (LoginParts.swift:10-25, `extension SwiftlyPartsTheme`)

private object LoginTheme {
    const val cardNameGap = 14f
    const val statusDot = 7f
    const val placeholderWidth = 0.55f
    const val placeholderHeight = 16f
    val codeToken = TypeToken(SwiftlyTokens.Size.codeFont, TypeWeight.Bold, 0f, 38f)
    const val codeSplit = 6f
    const val pinLine = 2f
    const val avatarLine = 1.5f
    const val letterShare = 0.42f
    /** The box of a brand mark on a welcome tile; the mark is fitted into it by the caller. */
    const val tileMark = 36f
    /** `Spacing.sm - Spacing.xs / 2` and `Spacing.xl - Spacing.xs / 2`, the half steps the Swift file writes out. */
    val gapMark = SwiftlyTokens.Spacing.sm - SwiftlyTokens.Spacing.xs / 2
    val dialogPad = SwiftlyTokens.Spacing.xl - SwiftlyTokens.Spacing.xs / 2
}

// MARK: Look

/** The colours that follow the user's look; the defaults are the design tokens. */
data class SwiftlyLoginLook(
    val card: Color = SwiftlyTokens.Colors.surfaceControl.color,
    val cell: Color = SwiftlyTokens.Colors.surfaceRaised.color,
    val text: Color = SwiftlyTokens.Colors.textPrimary.color,
    val quiet: Color = SwiftlyTokens.Colors.textTertiary.color,
    val line: Color = SwiftlyTokens.Colors.borderHairline.color,
    val accent: Color = SwiftlyTokens.Colors.accentSelection.color,
    val warning: Color = SwiftlyTokens.Colors.stateWarning.color,
    val scrim: Color = SwiftlyTokens.Colors.surfaceOverlay.color,
    val typeface: SwiftlyTypeface? = null,
) {
    companion object { val tokens = SwiftlyLoginLook() }
}

/** Ten feet instead of one arm: the tv set is the phone set at this factor. */
private val SwiftlyDevice.loginScale: Float get() = if (this == SwiftlyDevice.Tv) SwiftlyPartsTheme.tvScale else 1f

@Composable
private fun LoginTypeface(look: SwiftlyLoginLook, content: @Composable () -> Unit) =
    CompositionLocalProvider(LocalSwiftlyTypeface provides (look.typeface ?: SwiftlyTypeface.onest), content = content)

/** One text line in a type token and a colour (`partText(token).foregroundStyle`). */
@Composable
private fun LoginLine(
    text: String, token: TypeToken, color: Color, modifier: Modifier = Modifier,
    align: TextAlign = TextAlign.Start, maxLines: Int = Int.MAX_VALUE, tabular: Boolean = false,
) {
    val style = partText(token).copy(color = color, textAlign = align, fontFeatureSettings = if (tabular) "tnum" else null)
    BasicText(text, modifier, style, maxLines = maxLines, overflow = TextOverflow.Ellipsis)
}

// MARK: Server card

/** What the card says about the connection, in one dot and a word. */
class SwiftlyServerCardStatus(val text: String, val tone: Tone = Tone.Good) {
    enum class Tone { Good, Warning }
}

/**
 * The brand's own mark as the card and the pill show it: its file at the kind's height, and the name beside it where the brand
 * has no wordmark in the file. Never redrawn. [logo] draws the file into the modifier it gets (the height is set).
 */
@Composable
fun SwiftlyServerMark(
    logo: (@Composable (Modifier) -> Unit)?, height: Float, modifier: Modifier = Modifier, word: String? = null,
    wordToken: TypeToken = SwiftlyTokens.TypeScale.labelMiniTitle, look: SwiftlyLoginLook = SwiftlyLoginLook.tokens,
) {
    LoginTypeface(look) {
        Row(modifier, horizontalArrangement = Arrangement.spacedBy(LoginTheme.gapMark.dp), verticalAlignment = Alignment.CenterVertically) {
            if (logo != null) logo(Modifier.height(height.dp))
            if (word != null) LoginLine(word, wordToken, look.text)
        }
    }
}

/**
 * The server card. On the page while the server is still being checked (no name yet: a breathing bar, the typed address under
 * it) and filled in when the answer is there, so the card morphs instead of being replaced.
 */
@Composable
fun SwiftlyServerCard(
    mark: @Composable () -> Unit, name: String?, host: String, modifier: Modifier = Modifier,
    status: SwiftlyServerCardStatus? = null, device: SwiftlyDevice = SwiftlyDevice.current, look: SwiftlyLoginLook = SwiftlyLoginLook.tokens,
) {
    val k = device.loginScale
    LoginTypeface(look) {
        Column(
            modifier.fillMaxWidth()
                .background(look.card, smoothRoundedShape(SwiftlyCorner.card.dp))
                .padding(
                    start = (SwiftlyTokens.Size.serverCardPadX * k).dp, end = (SwiftlyTokens.Size.serverCardPadX * k).dp,
                    top = (SwiftlyTokens.Size.serverCardPadX * k).dp, bottom = (SwiftlyTokens.Size.serverCardPadY * k).dp,
                )
                .semantics(mergeDescendants = true) { },
        ) {
            Box(Modifier.fillMaxWidth().height((SwiftlyTokens.Size.brandLine * k).dp)) {
                Box(Modifier.align(Alignment.CenterStart)) { mark() }
                if (status != null) Box(Modifier.align(Alignment.CenterEnd)) { StatusLine(status, k, look) }
            }
            Box(Modifier.padding(top = (LoginTheme.cardNameGap * k).dp)) {
                if (name != null) {
                    LoginLine(name, SwiftlyTokens.TypeScale.headingState.scaled(k), look.text, maxLines = 1)
                } else {
                    Box(Modifier.fillMaxWidth().height((SwiftlyTokens.TypeScale.headingState.lineHeight * k).dp)) {
                        Box(
                            Modifier.fillMaxWidth(LoginTheme.placeholderWidth).height((LoginTheme.placeholderHeight * k).dp)
                                .swiftlyBreathing()
                                .background(look.cell, smoothRoundedShape(SwiftlyTokens.Radius.small.dp)),
                        )
                    }
                }
            }
            LoginLine(
                host, SwiftlyTokens.TypeScale.captionDefault.scaled(k), look.quiet,
                Modifier.padding(top = (SwiftlyTokens.Spacing.xs / 2).dp), maxLines = 1,
            )
        }
    }
}

@Composable
private fun StatusLine(status: SwiftlyServerCardStatus, k: Float, look: SwiftlyLoginLook) {
    val warning = status.tone == SwiftlyServerCardStatus.Tone.Warning
    Row(horizontalArrangement = Arrangement.spacedBy(LoginTheme.gapMark.dp), verticalAlignment = Alignment.CenterVertically) {
        Box(Modifier.size((LoginTheme.statusDot * k).dp).background(if (warning) look.warning else look.accent, CircleShape))
        LoginLine(status.text, SwiftlyTokens.TypeScale.captionDefault.scaled(k), if (warning) look.warning else look.quiet)
    }
}

// MARK: Codes

/**
 * A code in single cells (Quick Connect, the Plex link): nobody reads six characters in a row off a screen without errors.
 * [slots] keeps empty cells while the code is not there yet; [split] leaves a gap after that many cells; [active] marks the cell
 * the next character goes into; [dimmed] greys a code that has expired.
 */
@Composable
fun SwiftlyCode(
    characters: List<Char>, modifier: Modifier = Modifier, slots: Int? = null, split: Int? = null, active: Int? = null,
    dimmed: Boolean = false, device: SwiftlyDevice = SwiftlyDevice.current, look: SwiftlyLoginLook = SwiftlyLoginLook.tokens,
) {
    val count = max(slots ?: characters.size, characters.size)
    val tv = device == SwiftlyDevice.Tv
    val cellW = if (tv) SwiftlyTokens.TV.Metrics.codeCellW else SwiftlyTokens.Size.codeCellW
    val cellH = if (tv) SwiftlyTokens.TV.Metrics.codeCellH else SwiftlyTokens.Size.codeCellH
    val token = if (tv) LoginTheme.codeToken.scaled(SwiftlyTokens.TV.Metrics.codeFont / SwiftlyTokens.Size.codeFont) else LoginTheme.codeToken
    val shape = smoothRoundedShape((if (tv) SwiftlyTokens.Radius.tile else SwiftlyTokens.Radius.field).dp)
    val spoken = characters.joinToString(" ")
    LoginTypeface(look) {
        Row(
            modifier.clearAndSetSemantics { contentDescription = spoken },
            horizontalArrangement = Arrangement.spacedBy((if (tv) SwiftlyTokens.Spacing.md else SwiftlyTokens.Spacing.sm).dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            for (i in 0 until count) {
                if (split != null && i == split) Spacer(Modifier.width(LoginTheme.codeSplit.dp))
                Box(
                    // Eight characters and more share the width of a narrow phone; a shorter code keeps its cells.
                    (if (count >= 8) Modifier.weight(1f, fill = false) else Modifier).size(cellW.dp, cellH.dp).background(look.cell, shape)
                        .then(if (active == i) Modifier.border(LoginTheme.pinLine.dp, look.text, shape) else Modifier),
                    contentAlignment = Alignment.Center,
                ) {
                    LoginLine(if (i < characters.size) characters[i].toString() else " ", token, if (dimmed) look.quiet else look.text, tabular = true)
                }
            }
        }
    }
}

/** The PIN's cells: a dot for every digit typed, the stronger edge on the cell the next digit goes into. */
@Composable
fun SwiftlyPinCells(
    filled: Int, modifier: Modifier = Modifier, count: Int = 4, showsActive: Boolean = true,
    device: SwiftlyDevice = SwiftlyDevice.current, look: SwiftlyLoginLook = SwiftlyLoginLook.tokens,
) {
    val k = device.loginScale
    val shape = smoothRoundedShape(SwiftlyTokens.Radius.field.dp)
    Row(modifier, horizontalArrangement = Arrangement.spacedBy((SwiftlyTokens.Spacing.md * k).dp)) {
        for (i in 0 until count) {
            val isActive = showsActive && i == min(filled, count - 1)
            Box(
                Modifier.size((SwiftlyTokens.Size.pinCellW * k).dp, (SwiftlyTokens.Size.pinCellH * k).dp).background(look.card, shape)
                    .then(if (isActive) Modifier.border(LoginTheme.pinLine.dp, look.text, shape) else Modifier),
                contentAlignment = Alignment.Center,
            ) {
                Box(
                    Modifier.size((SwiftlyTokens.Size.pinDot * k).dp).alpha(if (i < filled) 1f else 0f).background(look.text, CircleShape),
                )
            }
        }
    }
}

// MARK: People

/** The round person: the picture when there is one ([image], drawn by the app), else the first letter. */
@Composable
fun SwiftlyLoginAvatar(
    name: String, modifier: Modifier = Modifier, image: (@Composable (Modifier) -> Unit)? = null, size: Float? = null,
    look: SwiftlyLoginLook = SwiftlyLoginLook.tokens,
) {
    val side = size ?: SwiftlyTokens.Size.profileFace
    Box(modifier.size(side.dp).clearAndSetSemantics { }.background(look.cell, CircleShape), contentAlignment = Alignment.Center) {
        BasicText(
            name.trim().take(1).uppercase(),
            style = partDrawnText(side * LoginTheme.letterShare, TypeWeight.Semibold).copy(color = look.quiet),
        )
        if (image != null) image(Modifier.fillMaxSize().clip(CircleShape))
    }
}

/** The label under a person: an optional lock before the name, two lines at most, centred. */
@Composable
private fun PersonName(name: String, lock: SwiftlyGlyphSlot?, color: Color, look: SwiftlyLoginLook) {
    Row(horizontalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.xs.dp), verticalAlignment = Alignment.CenterVertically) {
        if (lock != null) DrawGlyph(lock, SwiftlyTokens.TypeScale.captionSmall.size.dp, color)
        LoginLine(name, SwiftlyTokens.TypeScale.labelChip, color, align = TextAlign.Center, maxLines = 2)
    }
}

/**
 * A person on "Wer schaut?" or the Plex profiles: the picture over the name. [lock] puts a small lock before the name (a profile
 * with a PIN).
 */
@Composable
fun SwiftlyPerson(
    name: String, onClick: () -> Unit, modifier: Modifier = Modifier, image: (@Composable (Modifier) -> Unit)? = null,
    lock: SwiftlyGlyphSlot? = null, look: SwiftlyLoginLook = SwiftlyLoginLook.tokens,
) {
    val source = remember { MutableInteractionSource() }
    LoginTypeface(look) {
        Column(
            modifier.fillMaxWidth().swiftlyPressable(source, SwiftlyTokens.State.pressedScale, onClick = onClick),
            horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.sm.dp),
        ) {
            SwiftlyLoginAvatar(name, image = image, look = look)
            PersonName(name, lock, look.text, look)
        }
    }
}

/** The add circle with its plus glyph and a translated label (Swift: `SwiftlyPerson(add:plus:)`). */
@Composable
fun SwiftlyAddPerson(
    label: String, plus: SwiftlyGlyphSlot, onClick: () -> Unit, modifier: Modifier = Modifier, look: SwiftlyLoginLook = SwiftlyLoginLook.tokens,
) {
    val source = remember { MutableInteractionSource() }
    LoginTypeface(look) {
        Column(
            modifier.fillMaxWidth().swiftlyPressable(source, SwiftlyTokens.State.pressedScale, onClick = onClick),
            horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.sm.dp),
        ) {
            Box(
                Modifier.size(SwiftlyTokens.Size.profileFace.dp).border(LoginTheme.avatarLine.dp, look.line, CircleShape),
                contentAlignment = Alignment.Center,
            ) { DrawGlyph(plus, SwiftlyTokens.TypeScale.headingSection.size.dp, look.quiet) }
            PersonName(label, null, look.quiet, look)
        }
    }
}

/**
 * The people in a grid that grows with the width: as many columns as fit [SwiftlyTokens.Size.profileFace] + `md` each, cells
 * of equal width, rows top aligned.
 */
@Composable
fun SwiftlyPeople(modifier: Modifier = Modifier, content: @Composable () -> Unit) {
    val minWidth = SwiftlyTokens.Size.profileFace + SwiftlyTokens.Spacing.md
    Layout(content, modifier) { measurables, c ->
        val gap = SwiftlyTokens.Spacing.lg.dp.roundToPx()
        val rowGap = SwiftlyTokens.Spacing.blockGap.dp.roundToPx()
        val width = if (c.hasBoundedWidth) c.maxWidth else minWidth.dp.roundToPx()
        val columns = max(1, (width + gap) / (minWidth.dp.roundToPx() + gap))
        val cell = (width - gap * (columns - 1)) / columns
        val placeables = measurables.map { it.measure(Constraints(minWidth = cell, maxWidth = cell)) }
        val rows = placeables.chunked(columns)
        val heights = rows.map { r -> r.maxOf { it.height } }
        val total = heights.sum() + rowGap * max(0, rows.size - 1)
        layout(width, total) {
            var y = 0
            rows.forEachIndexed { r, row ->
                row.forEachIndexed { i, p -> p.place(i * (cell + gap), y) }
                y += heights[r] + rowGap
            }
        }
    }
}

// MARK: Welcome: which server

/** One tile of the welcome grid: the brand's own mark, its name under it where the mark is no wordmark. */
class SwiftlyKindChoice(
    val id: String,
    /** The brand's mark, sized by the caller (never redrawn); the tile centres it in a box [LoginTheme.tileMark] high. */
    val mark: @Composable () -> Unit,
    /** The visible name under the mark; `null` when the mark is the brand's wordmark and already says it. */
    val name: String?,
    /** What TalkBack says for the tile ("Plex-Konto" where the tile shows the Plex wordmark). */
    val label: String,
    val identifier: String,
    val onClick: () -> Unit,
)

/**
 * Which server (Player and Music): the kinds as a two-column grid of equal tiles, the brands' own marks with the name under each
 * where the mark is no wordmark. Filled in reading order. A heading goes above when the grid follows other groups. The tiles press
 * like the neighbouring rows ([swiftlyWashPress]), the fill and corner follow the groups. [margin] is the page margin the groups
 * above use.
 */
@Composable
fun SwiftlyKindGrid(
    choices: List<SwiftlyKindChoice>, modifier: Modifier = Modifier, title: String? = null,
    margin: Float = SwiftlyTokens.Spacing.page, look: SwiftlyLoginLook = SwiftlyLoginLook.tokens,
) {
    LoginTypeface(look) {
        Column(modifier.fillMaxWidth().padding(top = SwiftlyTokens.Spacing.groupTop.dp, start = margin.dp, end = margin.dp)) {
            if (title != null) {
                LoginLine(
                    title, SwiftlyTokens.TypeScale.labelTile, look.quiet,
                    Modifier.fillMaxWidth().padding(horizontal = (SwiftlyTokens.Spacing.rowPadH + SwiftlyTokens.Spacing.xs).dp)
                        .padding(bottom = SwiftlyTokens.Spacing.md.dp).semantics { heading() },
                )
            }
            Column(verticalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.tileGap.dp)) {
                // Two per line; an odd last choice keeps its half width.
                choices.chunked(2).forEach { line ->
                    Row(horizontalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.tileGap.dp), verticalAlignment = Alignment.CenterVertically) {
                        line.forEach { Box(Modifier.weight(1f)) { KindTile(it, look) } }
                        if (line.size < 2) Spacer(Modifier.weight(1f))
                    }
                }
            }
        }
    }
}

@Composable
private fun KindTile(c: SwiftlyKindChoice, look: SwiftlyLoginLook) {
    Column(
        Modifier.fillMaxWidth()
            .clip(smoothRoundedShape(SwiftlyCorner.group.dp))
            .background(look.card)
            .semantics { contentDescription = c.label; testTag = c.identifier }
            .swiftlyWashPress(onClick = c.onClick)
            .heightIn(min = SwiftlyTokens.Size.welcomeTileSmall.dp)
            .padding(horizontal = SwiftlyTokens.Spacing.md.dp, vertical = SwiftlyTokens.Spacing.lg.dp),
        horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.md.dp, Alignment.CenterVertically),
    ) {
        // The mark keeps its size at every text size; the name under it follows the system size.
        // A mark taller than the box (the Engine's 42 in the 36 box) overflows it evenly, as a SwiftUI fixed frame inside `.frame(height:)` does.
        Box(Modifier.height(LoginTheme.tileMark.dp), contentAlignment = Alignment.Center) { Box(Modifier.wrapContentSize(unbounded = true)) { c.mark() } }
        if (c.name != null) LoginLine(c.name, SwiftlyTokens.TypeScale.labelRowTitle, look.text, align = TextAlign.Center, maxLines = 2)
    }
}

// MARK: Texts

/** The title block of a step: the headline, one line under it, the Plex account and the small print. [title] is `null` when the subpage header already says it. */
@Composable
fun SwiftlyLoginTitle(
    title: String?, modifier: Modifier = Modifier, line: String? = null, account: String? = null, note: String? = null,
    look: SwiftlyLoginLook = SwiftlyLoginLook.tokens,
) {
    fun has(s: String?) = s?.takeIf { it.isNotEmpty() }
    LoginTypeface(look) {
        Column(modifier.fillMaxWidth(), horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.sm.dp)) {
            has(title)?.let { LoginLine(it, SwiftlyTokens.TypeScale.titleLarge, look.text, Modifier.semantics { heading() }, TextAlign.Center) }
            has(line)?.let { LoginLine(it, SwiftlyTokens.TypeScale.bodyDefault, look.quiet, align = TextAlign.Center) }
            has(account)?.let { LoginLine(it, SwiftlyTokens.TypeScale.labelGroup, look.quiet, Modifier.semantics { testTag = "login-account" }, TextAlign.Center) }
            has(note)?.let { LoginLine(it, SwiftlyTokens.TypeScale.captionDefault, look.quiet, Modifier.semantics { testTag = "login-note" }, TextAlign.Center) }
        }
    }
}

/** What a [SwiftlyLoginText] line is for. */
enum class SwiftlyLoginTextRole {
    /** Under the title, centred (the plex.tv/link line). */
    Line,
    /** The small print, centred. */
    Note,
    /** An error under a field: centred like the rest of the page, in the error colour (never the accent: that is the link's). */
    Error,
    /** The hint and the wait line under a code, centred. */
    Hint,
}

/** One line of text on a step's page. */
@Composable
fun SwiftlyLoginText(text: String?, role: SwiftlyLoginTextRole, modifier: Modifier = Modifier, look: SwiftlyLoginLook = SwiftlyLoginLook.tokens) {
    if (text == null) return
    LoginTypeface(look) {
        when (role) {
            SwiftlyLoginTextRole.Error -> LoginLine(
                text, SwiftlyTokens.TypeScale.bodySmall, SwiftlyTokens.Colors.stateError.color,
                modifier.fillMaxWidth().padding(top = SwiftlyTokens.Spacing.sm.dp), TextAlign.Center,
            )
            SwiftlyLoginTextRole.Line -> LoginLine(text, SwiftlyTokens.TypeScale.bodyDefault, look.quiet, modifier, TextAlign.Center)
            SwiftlyLoginTextRole.Note -> LoginLine(text, SwiftlyTokens.TypeScale.captionDefault, look.quiet, modifier, TextAlign.Center)
            SwiftlyLoginTextRole.Hint -> LoginLine(text, SwiftlyTokens.TypeScale.bodySmall, look.quiet, modifier, TextAlign.Center, tabular = true)
        }
    }
}

// MARK: The question

/** The http question: the page dimmed, one dialog, two equal buttons. */
@Composable
fun SwiftlyAskDialog(
    title: String, cancel: String, confirm: String, onCancel: () -> Unit, onConfirm: () -> Unit, modifier: Modifier = Modifier,
    text: String? = null, look: SwiftlyLoginLook = SwiftlyLoginLook.tokens, buttons: SwiftlyButtonLook = SwiftlyButtonLook.tokens,
) {
    LoginTypeface(look) {
        Box(
            modifier.fillMaxSize().background(look.scrim)
                // The scrim takes every touch: the page below stands still while the question is open.
                .clickable(interactionSource = remember { MutableInteractionSource() }, indication = null, onClick = {}),
            contentAlignment = Alignment.Center,
        ) {
            Column(
                Modifier.padding(horizontal = SwiftlyTokens.Spacing.xl.dp).widthIn(max = SwiftlyTokens.Size.httpDialog.dp)
                    .background(look.card, smoothRoundedShape(SwiftlyCorner.card.dp))
                    .padding(LoginTheme.dialogPad.dp),
                horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(SwiftlyTokens.Spacing.md.dp),
            ) {
                LoginLine(title, SwiftlyTokens.TypeScale.headingCategory, look.text, align = TextAlign.Center)
                if (text != null) LoginLine(text, SwiftlyTokens.TypeScale.bodySmall, look.quiet, align = TextAlign.Center)
                Row(Modifier.padding(top = SwiftlyTokens.Spacing.sm.dp), horizontalArrangement = Arrangement.spacedBy(LoginTheme.gapMark.dp)) {
                    SwiftlyButton(cancel, SwiftlyButtonStyle(SwiftlyButtonMode.Secondary, SwiftlyButtonSize.Regular, look = buttons), onCancel, Modifier.weight(1f))
                    SwiftlyButton(confirm, SwiftlyButtonStyle(SwiftlyButtonMode.Primary, SwiftlyButtonSize.Regular, look = buttons), onConfirm, Modifier.weight(1f))
                }
            }
        }
    }
}

// MARK: The shake

/**
 * The wrong-password shake: the core bumps a counter, the view moves sideways once per bump (`Size.shake`, two periods over
 * `Motion.shake.response`, ease out). Nothing under Reduce Motion.
 */
fun Modifier.swiftlyShake(count: Int): Modifier = composed {
    val reduce = LocalReduceMotion.current
    val amount = remember { Animatable(0f) }
    val target = remember { floatArrayOf(0f) }
    val first = remember { booleanArrayOf(true) }
    LaunchedEffect(count) {
        if (first[0]) { first[0] = false; return@LaunchedEffect }
        if (reduce) return@LaunchedEffect
        target[0] += 1f
        amount.animateTo(target[0], tween((SwiftlyTokens.Motion.shake.response * 1000).toInt(), easing = CubicBezierEasing(0f, 0f, 0.58f, 1f)))
    }
    this.graphicsLayer { translationX = (SwiftlyTokens.Size.shake * sin(amount.value * PI * 4)).toFloat().dp.toPx() }
}
