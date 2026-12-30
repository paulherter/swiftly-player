// Twin of Parts/PartsTheme.swift: values the parts share that no design token names yet. A value two parts need gets a name
// here once, never a number inside a part. Lengths are in points (1 pt = 1 dp on Android, see `Float.pt`); times in seconds.
// Same names as Swift. The text-scaling switch and the typeface are CompositionLocals at the end of the file.
package de.paulherter.swiftly.design.parts

import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.ReadOnlyComposable
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.unit.Density
import de.paulherter.swiftly.design.SwiftlyPending
import de.paulherter.swiftly.design.SwiftlyTokens
import de.paulherter.swiftly.design.SwiftlyType
import de.paulherter.swiftly.design.TypeToken
import de.paulherter.swiftly.design.TypeWeight

@Suppress("unused")
object SwiftlyPartsTheme {
    // Values the five parts share that no design token names yet. They live here, in the package theme, and not in
    // `design/tokens/tokens.json`: a value that two parts need gets a name once, never a number inside a view.
    // The primary button's fill: white, as the button has always been (`text.primary` is F5F5F7, slightly off).
    val buttonFill = Color(1f, 1f, 1f, 1f)
    // The unfilled rest of the progress line inside the button's bottom edge.
    val progressTrackOnFill = Color(0f, 0f, 0f, 0.08f)
    // A pointer over the white button: a little less than full.
    val hoverFill = 0.9f
    // The poster of a poster row, compact (a report) and regular (a request).
    val posterRowCompact = Size(48f, 72f)
    val posterRowRegular = Size(64f, 96f)
    // The text bars under a skeleton poster.
    val skeletonPosterBarCorner = 3.0f
    val skeletonTitleBar = 12.0f
    val skeletonSecondBar = 48.0f
    val skeletonSecondBarHeight = 10.0f
    // Opacity of a dimmed-on-press label (the Mac press look).
    val dimPressed = 0.6f
    // Hairline edge of a floating glass capsule.
    val floatEdge = 0.5f
    // Veil of the text wash under the finger (share of the primary text colour).
    val washPressed = 0.06f
    /** The press tone over the hover tone: 1.6 times [washPressed] (`SwiftlyWashPressStyle.wash`). */
    val washPressStrength = 1.6f
    // The large button (the Mac detail page's start button); between the primary 52 and a hero.
    val buttonLarge = 56.0f
    // Play glyph size and its gap to the label.
    val playGlyph = 17.0f
    val playGlyphGap = 8.0f
    // Largest share of the row the play button takes from regular width on (half the length on big screens).
    val wideButtonShare = 0.5f
    // Glyph sizes of the icon button: compact, regular, large.
    val iconGlyphSmall = 16.0f
    val iconGlyph = 20.0f
    val iconGlyphLarge = 22.0f
    // The action row's field (`SwiftlyButtonMode.iconColumn`): its height (the play button's above it), and the gap
    // between glyph and word and between fields.
    val columnHeight = SwiftlyTokens.Size.primaryHeight
    val columnGap = 5.0f
    // The facts line: gap between facts, between a glyph and its word, the glyph size.
    val factsGap = 14.0f
    // Least height of a label/value fact row.
    val factRowMin = 36.0f
    val factsInnerGap = 5.0f
    val factsGlyph = 13.0f
    // Loading spinner diameters: on a wide button, on an icon button.
    val spinner = 18.0f
    val spinnerSmall = 14.0f
    // The ring's line width.
    val spinnerLine = 2.0f
    // Skeleton:
    // Lowest opacity of a breathing placeholder; one breath is `motion.skeleton` (1.4 s).
    val skeletonLow = 0.5f
    // The band of light over placeholder bars: share of the width, seconds for one pass.
    val lightWidth = 0.55f
    val lightPass = 1.8f
    // Channel row: room for the number, the logo, the lines.
    val skeletonChannelLead = 54.0f
    val skeletonLogo = Size(64f, 40f)
    val skeletonTitleWidth = 170.0f
    val skeletonTitleHeight = 12.0f
    val skeletonSubWidth = 120.0f
    val skeletonSubHeight = 10.0f
    val skeletonLineCorner = 3.0f
    val skeletonBarCorner = 2.0f
    // Guide grid: the channel mark in the first column.
    val skeletonGuideLogo = Size(32f, 24f)
    val skeletonGuideLead = 6.0f
    // Card stack: how much darker each card behind is, how much smaller, the shadow.
    val skeletonDepthStep = 0.10f
    val skeletonScaleStep = 0.05f
    val skeletonShadow = 0.28f
    val skeletonShadowDrop = 3.0f
    // Status page:
    // The icon inside the disc, the plate of a problem card, the text column.
    val statusSymbol = 28.0f
    val statusSymbolInline = 30.0f
    val statusPlate = 52.0f
    val statusPlateSymbol = 22.0f
    val statusTextWidth = 300.0f
    val statusTextWidthWide = 360.0f
    // The Apple TV set is the phone set at this factor (ten feet instead of one arm).
    val tvScale = 2.0f
    // The entrance of a whole status page: fade and scale from here (never from 0).
    val statusEntryScale = 0.97f
    // The icon dims to this while the page tries again.
    val statusBusy = 0.45f
    // Inline hint: space above.
    val statusInlineTop = 40.0f
    // tvOS focus: the ring stands this far outside the button, and the button grows a little.
    val focusOffset = 3.0f
    val focusScale = 1.05f
    // The Apple TV button: label, grey at rest, growth on focus, press, the one faint shadow of a focused thing.
    val tvButtonLabel = TypeToken(size = 30f, weight = TypeWeight.Semibold, tracking = 0f, lineHeight = 36f)
    val tvButtonRest = 0.10f
    val tvButtonFocusScale = 1.06f
    val tvPressedScale = 0.97f
    val tvLiftShadow = 0.12f
    // The switch knob.
    val knobFill = buttonFill
    // Gap between a chip's icon and its word.
    val chipIconGap = 6.0f
    // A chip is 32 pt tall; the touch target reaches this far above and below it (32 + 2 x 7 = 46).
    val chipTouchExtra = 7.0f
    // Inner padding of the segmented control around its segments.
    val segmentInset = 3.0f
    // Page tabs: space under the label before the line, reach of the touch target above the label, gap between the
    // label and its chevron, the middle gap of the three the row tries, thickness of the line.
    val tabBottom = 11.0f
    val tabTouchReach = 15.0f
    val tabChevronGap = 5.0f
    val tabGapMiddle = 18.0f
    val tabLine = 2.0f
    val tabHairline = 1.0f
    // Field: gap between the leading icon and the entry, width of the icon column, size of the small trailing icons.
    val fieldIconGap = SwiftlyTokens.Spacing.md
    val fieldIconColumn = 20.0f
    val fieldTrailingGlyph = 17.0f
    // Width of the focus line: 2 instead of 1, so focus does not depend on colour alone.
    val fieldFocusLine = 2.0f
    // Width of the icon (or check) column in a row: the labels start at the same x with or without an icon.
    val rowIconColumn = 26.0f
    // Rows:
    // Glyph size in the icon column of a row on touch and Mac; the Apple TV set is twice that (as the app has always had).
    val rowIconSize = 20.0f
    val rowIconTV = 40.0f
    val rowIconColumnTV = 52.0f
    // Row height on the Mac (the pointer is more exact than a finger) and on Apple TV.
    val rowHeightMac = 48.0f
    val rowHeightTV = 84.0f
    // Apple TV rows: gap between icon, title and value, side inset (the focus surface fills the row), gap value to arrow.
    val rowGapTV = 28.0f
    val rowInsetTV = 26.0f
    val rowValueGapTV = 12.0f
    val rowTitleTV = TypeToken(size = 30f, weight = TypeWeight.Medium, tracking = 0f, lineHeight = 36f)
    val rowUnderTV = TypeToken(size = 24f, weight = TypeWeight.Regular, tracking = 0f, lineHeight = 30f)
    val rowGroupTitleTV = TypeToken(size = 44f, weight = TypeWeight.Bold, tracking = -0.4f, lineHeight = 52f)
    val rowGroupTitleGapTV = 20.0f
    /** The settings group on Apple TV: `radius.group` at the TV step (36: the touch 22 against the 84 pt row). */
    val rowGroupRadiusTV = de.paulherter.swiftly.design.SwiftlyTokens.TV.Radius.group
    // The arrow at the end of a row: touch and Mac, Apple TV.
    val rowArrow = TypeToken(size = 13f, weight = TypeWeight.Semibold, tracking = 0f, lineHeight = 16f)
    val rowArrowTV = TypeToken(size = 24f, weight = TypeWeight.Semibold, tracking = 0f, lineHeight = 30f)
    // Apple TV focus on a row: radius of the white surface, growth, the opacity of a locked row.
    val rowFocusRadius = 16.0f
    val rowFocusScale = 1.03f
    val rowLockedTV = 0.4f
    // Apple TV focus change on a row with Reduce Motion: linear and shorter (the normal one is `SwiftlyTokens.Motion.tvFocus`).
    val tvFocusReducedDuration = 0.1f
    // The label of a plain pick-list row while it holds focus.
    val rowPlainFocusedTV = TypeToken(size = 30f, weight = TypeWeight.Semibold, tracking = 0f, lineHeight = 36f)
    // The line between rows.
    val rowHairline = 1.0f
    // Switch:
    // Mac and Apple TV tracks (the touch switch is `SwiftlyTokens.Size.switch*`).
    val switchMac = Size(38f, 22f)
    val switchKnobMac = 16.0f
    val switchInsetMac = 3.0f
    val switchTV = Size(84f, 50f)
    val switchKnobTV = 42.0f
    val switchInsetTV = 4.0f
    val switchOffOnFocusTV = 0.18f
    val switchLockedOn = 0.35f
    val switchLockedKnob = 0.35f
    // Menu:
    // Rows of the menu: the slot of the check or the glyph before a label, the extra padding of a two-line row, the gap
    // between choices, the inset of a step row, the gap between a footer glyph and its word, the device glyph slot.
    val menuCheckSlot = 18.0f
    val menuRowPadV = 6.0f
    val menuCapsuleGap = 6.0f
    val menuStepInset = 2.0f
    val menuFooterGap = 7.0f
    val menuDeviceSlot = 17.0f
    // The readout of a step row ("0,3 s"): 28 pt, semibold.
    val menuReadout = TypeToken(size = 28f, weight = TypeWeight.Semibold, tracking = 0f, lineHeight = 32f)
    // Sheet and toast:
    // The handle of a sheet: a pill, white at this strength (darker than the card would read as a hole), and its place.
    val sheetHandle = Size(36f, 5f)
    val sheetHandleOpacity = 0.18f
    val sheetHandleTop = 8.0f
    // The card's surface runs this far below the screen: the opening spring overshoots, nothing may shine through.
    val sheetBleed = 400.0f
    // Width of the card on a regular-width screen (iPad, a large phone turned); the Mac's window sheet; the TV's panel.
    val sheetWidthRegular = 600.0f
    val sheetWidthMac = 480.0f
    val sheetWidthTV = 900.0f
    // A pull of this share of the card's height, or a flick faster than `sheetFlick` points per second, closes it.
    val sheetCloseShare = 0.25f
    val sheetFlick = 700.0f
    // Rubber band upward (the share `UIScrollView` uses) and the spring that takes over the finger's momentum.
    val sheetRubber = 0.55f
    val sheetSpringStiffness = 280.0f
    val sheetSpringDamping = 32.0f
    val sheetMomentumLimit = 25.0f
    // The card is put in place one beat after `opened` flips, so it measures itself below the screen first.
    const val sheetSettleMillis = 16L
    // A list in a sheet is as tall as its rows, at most this.
    val sheetListMax = 420.0f
    /** What a large sheet leaves free below the status bar. */
    val sheetLargeTop = 10.0f
    // The fade at the edge of a sheet list: its depth, and the travel over which it comes in (in steps of a tenth).
    val sheetFadeDepth = 36.0f
    val sheetFadeTravel = 24.0f
    // Heading: space above (the handle already gave 13) and below; an extra line of words under it.
    val sheetTitleTop = 4.0f
    val sheetTitleBottom = 14.0f
    // Without a handle above (Mac window, TV panel) the heading carries its own space above.
    val sheetTitleTopPanel = 18.0f
    // The small heading above a group of entries ("Libraries"): 11 semibold, wide capitals.
    val sheetGroup = TypeToken(size = 11f, weight = TypeWeight.Semibold, tracking = 1.54f, lineHeight = 13f)
    val sheetGroupTop = 12.0f
    val sheetGroupBottom = 4.0f
    // The Mac's and the TV's panel: padding, and the title of the TV's panel.
    val sheetPanelPad = 24.0f
    // The note under a heading.
    val sheetNote = TypeToken(size = 12f, weight = TypeWeight.Regular, tracking = 0f, lineHeight = 15f)
    // Toast. Touch: a capsule above the bottom edge. Mac: a 34 pt capsule with a hairline, placed by the page. TV: a
    // warning card with its symbol at the top.
    val toastText = TypeToken(size = 13f, weight = TypeWeight.Medium, tracking = 0f, lineHeight = 16f)
    val toastTextTV = TypeToken(size = 26f, weight = TypeWeight.Medium, tracking = 0f, lineHeight = 32f)
    val toastPadH = 18.0f
    val toastPadV = 12.0f
    val toastBottom = 34.0f
    val toastSide = 24.0f
    val toastMacHeight = 34.0f
    val toastMacPadH = 14.0f
    val toastPadHTV = 30.0f
    val toastPadVTV = 20.0f
    val toastGapTV = 16.0f
    val toastGlyphTV = 26.0f
    val toastWidthTV = 1100.0f
    val toastLineTV = 2.0f
    val toastLineTVOpacity = 0.3f
    // How long a toast stays: touch 3 s, longer texts 1 s per 18 characters, at most 6; TV always 6.
    val toastMin = 3.0f
    /** With a button it has to be read, decided and reached; by ear it also has to be found. */
    val toastMinAction = 5.0f
    val toastMinActionSpoken = 20.0f
    val toastMax = 6.0f
    val toastCharsPerSecond = 18.0f
    // The smallest touch target (Apple: 44 pt).
    val minTarget = SwiftlyTokens.Size.controlHeight
}

/**
 * The typeface the parts draw with. The package default is Onest; the app may pass its own. Android: a function from a token
 * to a TextStyle (SwiftUI's font + tracking pair becomes one style), [fixed] = ignore the system font scale.
 */
class SwiftlyTypeface(val style: (token: TypeToken, fixed: Boolean, density: Density) -> TextStyle) {
    companion object {
        val onest = SwiftlyTypeface { t, fixed, density -> SwiftlyType.style(t, fixed, density) }
    }
}

val LocalSwiftlyTypeface = compositionLocalOf { SwiftlyTypeface.onest }

/**
 * Whether the parts below follow the system text size (SwiftUI `swiftlyTextScales`). On everywhere except TV. Bars with a fixed
 * height and poster overlays turn it off at their own root.
 */
val LocalSwiftlyTextScales = compositionLocalOf { true }

/** Accessibility labels for design parts. Apps supply their catalog values at the root. */
data class SwiftlyPartLabels(val close: String, val loading: String, val actions: String)

val LocalSwiftlyPartLabels = compositionLocalOf { SwiftlyPartLabels("Close", "Loading", "Actions") }

/** Font and tracking of a type token in the app's typeface, growing with the system text size when the switch is on. */
@Composable
@ReadOnlyComposable
fun partText(token: TypeToken): TextStyle =
    LocalSwiftlyTypeface.current.style(token, !LocalSwiftlyTextScales.current, LocalDensity.current)

/** Font only, for icons: the size without letter spacing. */
@Composable
@ReadOnlyComposable
fun partFont(token: TypeToken): TextStyle = partText(token).copy(letterSpacing = androidx.compose.ui.unit.TextUnit.Unspecified)

/** Text drawn at a fixed size inside a picture (an avatar letter): the app's typeface, never scaled by the system text size. */
@Composable
@ReadOnlyComposable
fun partDrawnText(size: Float, weight: TypeWeight): TextStyle =
    LocalSwiftlyTypeface.current.style(TypeToken(size, weight, 0f, size * 1.25f), true, LocalDensity.current)

/** Turns the text scaling of everything below on or off. */
@Composable
fun SwiftlyTextScales(scales: Boolean, content: @Composable () -> Unit) =
    CompositionLocalProvider(LocalSwiftlyTextScales provides scales, content = content)

/**
 * Caps the system text size for a part built on fixed heights (tiles, bars, buttons); `swiftlyFixedHeightType`. Put it on the
 * part's root, never on a page, so flowing text keeps growing.
 */
@Composable
fun SwiftlyFixedHeightType(content: @Composable () -> Unit) {
    val d = LocalDensity.current
    val capped = Density(d.density, d.fontScale.coerceAtMost(SwiftlyPending.typeCapFixedHeight))
    CompositionLocalProvider(LocalDensity provides capped, content = content)
}
