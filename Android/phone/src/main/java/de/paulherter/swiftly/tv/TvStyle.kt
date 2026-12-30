package de.paulherter.swiftly.tv

import de.paulherter.swiftly.design.parts.LocalSwiftlyOverVideo
import de.paulherter.swiftly.design.parts.SwiftlyTvLook as Look
import de.paulherter.swiftly.design.parts.swiftlyCoverGlass
import de.paulherter.swiftly.design.parts.swiftlyGlass
import de.paulherter.swiftly.AppLog
import de.paulherter.swiftly.shared.FieldContent
import de.paulherter.swiftly.shared.autofillAs
import de.paulherter.swiftly.shared.VisibilityProtection
import de.paulherter.swiftly.shared.DesignTokens
import de.paulherter.swiftly.shared.Glyph
import de.paulherter.swiftly.shared.Symbol
import de.paulherter.swiftly.shared.Strength
import androidx.compose.animation.core.CubicBezierEasing
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.ui.draw.drawWithCache
import androidx.compose.ui.composed
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.drawOutline
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.translate
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import de.paulherter.swiftly.design.smoothRoundedShape
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.first
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusProperties
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.layout.layout
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.positionInRoot
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.input.VisualTransformation
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import de.paulherter.swiftly.ServerPicture
import androidx.compose.ui.platform.LocalContext
import de.paulherter.swiftly.shared.Motion
import de.paulherter.swiftly.shared.Theme
import de.paulherter.swiftly.shared.motionReduced
import de.paulherter.swiftly.shared.translated

/**
 * Mirrors the tvOS style (`Sources/tvOS/Style.swift`). **Points are halved to dp**: tvOS lays out
 * on 1920 points, a 1080p TV is 960 dp on Android. Colors come unchanged from `Theme`.
 *
 * The TV type scale is exactly double the phone scale step by step (56 / 44 / 40 / 34 / 30 / 30 /
 * 26 / 24 / 22 / 20), so halving it yields the phone scale: 28 / 22 / 20 / 17 / 15 / 15 / 13 / 12 /
 * 11 / 10. The same holds for letter spacing, since it is em times point size.
 *
 * **`TvTheme` therefore has no type scale of its own** and points at `Theme`: changing a phone step
 * changes the TV too.
 *
 * The one rule behind it all: **focus is white, selection is accent.**
 */
/** The generated `tv` tokens are in Apple TV points; an Android TV lays out in dp at half of that. */
internal fun tvDp(points: Float): Dp = (points * 0.5f).dp

object TvTheme {
    /**
     * **How long a focus request waits until the node exists.** `requestFocus()` in the same frame as
     * the attach often finds no node yet; one frame plus some slack is enough. One value so all
     * call sites wait the same.
     */
    const val focusDeadline = 30L
    val edgePage = TvSpec.edgePage
    val edgeTop = TvSpec.edgeTop
    /** The glass bar of the tabs, the bookmark and the profile picture beside it. */
    val stripHeight = tvDp(Look.barHeight)
    /** The 60 pt safe area tvOS keeps on top of the guide's own padding: that page ignores the safe area only at its sides. */
    val guideSafeTop = tvDp(60f)
    /** Between tiles in a row: tvOS `Theme.tileSpacing`, 52 pt (the generated `tile-gap` token says 40; the pruefer measured tvOS's pitch 261 against 254 on Start, Folgen and Besetzung). */
    val tileSpacing = tvDp(52f)
    val posterWidth = tvDp(DesignTokens.Tv.SIZE_POSTER_WIDTH)
    val posterHeight = tvDp(DesignTokens.Tv.SIZE_POSTER_HEIGHT)
    val landscapeWidth = tvDp(DesignTokens.Tv.SIZE_LANDSCAPE_WIDTH)
    val landscapeHeight = tvDp(DesignTokens.Tv.SIZE_LANDSCAPE_HEIGHT)
    /**
     * **Where the content of every page starts** (tvOS `Theme.contentTop`: 220 pt, a hand-set step above the generated
     * `TV.Spacing.contentTop` 196): the Start title, the chip row of Filme / Serien / Merkliste, the search field and the title
     * of a detail page all stand on this one line. One token, so no page carries a number of its own.
     */
    val contentTop = tvDp(220f)
    /** **Where a list page starts** (tvOS `Theme.listTop`): the filters of Filme, Serien and the watchlist, the keyboard of the search. */
    val listTop = tvDp(de.paulherter.swiftly.design.SwiftlyTokens.TV.Spacing.contentTop)
    /** From the filters of a list page to its grid (tvOS `Theme.listChipGap`); a page that carries its name above keeps [capsuleRailPadding]. */
    val listChipGap = tvDp(de.paulherter.swiftly.design.SwiftlyTokens.TV.Spacing.railGap)
    /** How far a page has to move before the tabs get their shade (tvOS `LibraryScroll.veilFrom`). */
    val veilFrom = tvDp(64f)
    /** The Start hero: the 510 pt of the tokens, grown by the step `contentTop` has over the token's 196 (tvOS `Theme.heroHeight`). */
    val heroHeight = tvDp(DesignTokens.Tv.SIZE_HERO_HEIGHT) + (contentTop - tvDp(de.paulherter.swiftly.design.SwiftlyTokens.TV.Spacing.contentTop)) +
        /* the info block grew by the 4 dp of `detailsPadding`, less the 2.5 dp it was measured to need (the first row's name on tvOS's line) */ 1.5.dp
    /** 28 gap + 10 air + 12 head room; the air absorbs the magnification. */
    val railsSpacing = tvDp(DesignTokens.Tv.SPACE_RAIL_GAP)
    val railsPadding = 10.dp
    /** 28 pt: between row title and tiles (was 36 in 1.0). */
    val titleSpacing = 14.dp
    /** The season title stands nearer its episodes than a row title does (tvOS `Theme.seasonTitleTuck`, 20 pt). */
    val seasonTitleTuck = 10.dp
    /** Side padding of the season title's focus plate (`Spacing.md` at the TV step, 18 pt). */
    val seasonTitleInner = tvDp(18f)
    /** A grey labelled button and a lone symbol (tvOS `SwiftlyPartsTheme.tvHeight(.secondary / .icon, .regular)`, 66 pt). */
    val buttonHeight = tvDp(66f)
    /** The same two one size down (`.compact`, 56 pt): from this height on the lone symbol is the small one. */
    val buttonHeightCompact = tvDp(56f)
    /** A text field (tvOS `InputField`): 78 pt high, 32 pt inside, 16 pt between its symbol and the text. */
    val fieldHeight = tvDp(78f)
    val fieldInner = tvDp(32f)
    val fieldGap = tvDp(16f)
    /** Side padding of a labelled grey button: `Spacing.xl` at the TV step (36 pt). */
    val buttonInner = tvDp(36f)
    /** The main button of a status page (`.primary`, `.large`, 86 pt): as Play, one size up, without a symbol. */
    val statusButtonHeight = tvDp(Look.statusHeight)
    /** The button row a detail header reserves; its height was measured against tvOS and does not follow `buttonHeight`. */
    private val headerButtonRow = tvDp(DesignTokens.Tv.SIZE_PRIMARY_HEIGHT)
    val chipHeight = tvDp(DesignTokens.Tv.SIZE_CHIP_HEIGHT)
    /** Inside a chip or capsule: 24 pt at the sides, 12 pt between symbol and word (tvOS `SwiftlyChipStyle`, device `.tv`). */
    val chipInner = tvDp(24f)
    val chipGap = tvDp(12f)
    /** Between the capsules of a page's chip row, and the hairline that parts them (tvOS `TV.Spacing.sm`, `SwiftlyChipDividerTV`). */
    val chipRowGap = tvDp(de.paulherter.swiftly.design.SwiftlyTokens.TV.Spacing.sm)
    val chipDividerHeight = tvDp(de.paulherter.swiftly.design.SwiftlyTokens.TV.Spacing.lg)
    val rowsHeight = TvSpec.rowsHeight
    /** A row of a menu. */
    val menuRowHeight = tvDp(Look.menuRowHeight)
    /** Side padding of a pick-list row and of the heading and hairline between such rows (tvOS `rowInsetTV`, 26 pt). */
    val rowInner = tvDp(26f)
    /** A status page under a page's chips: 48 pt below them, centred in a zone of 500 pt, its words at most 600 pt wide. */
    val statusGap = tvDp(48f)
    val statusZone = tvDp(500f)
    val statusTextWidth = tvDp(600f)
    /** The card of a panel under its trigger (tvOS `ActionPanel`): inset, width of a selection and of an action list, gap to the trigger. */
    val panelInset = tvDp(Look.menuInset)
    val panelMenuWidth = tvDp(420f)
    val panelWidth = tvDp(620f)
    val panelGap = tvDp(16f)
    // MARK: Corners of the pages (`SwiftlyTvLook`, shared with the Apple TV). The film and the channel player keep the ones below.
    val cornerPoster = tvDp(Look.poster)
    /** A 16:9 tile. */
    val cornerWide = tvDp(Look.tile)
    val cornerPlay = tvDp(Look.play)
    /** A labelled grey button, a field, a small surface. */
    val cornerGrey = tvDp(Look.button)
    val cornerRow = tvDp(Look.row)
    val cornerMenuRow = tvDp(Look.menuRow)
    val cornerCard = tvDp(Look.card)
    val cornerCover = tvDp(Look.cardCover)
    val cornerCoverSmall = tvDp(Look.rowCover)
    val cornerBox = tvDp(Look.group)
    val cornerCell = tvDp(Look.guideCell)
    val cornerKey = tvDp(Look.key)
    /**
     * **The corner scale comes from the `tv` tokens** (`radius.small` 14, `radius.control` 16, `radius.tile` 24,
     * `radius.card` 26 in Apple TV points), halved to dp: 7 / 8 / 12 / 13. Every rounded rectangle
     * goes through `smoothRoundedShape` (60 % smoothing).
     */
    val corner = tvDp(DesignTokens.Tv.RADIUS_CONTROL)
    val cornerTile = tvDp(DesignTokens.Tv.RADIUS_TILE)
    /** A landscape tile's picture: `radius.tileWide` (tvOS `SwiftlyTileMetrics.radius(.landscape, .tv)`: 20 x 1.5 = 30 pt), not the poster's 24. */
    val cornerTileWide = tvDp(de.paulherter.swiftly.design.SwiftlyTokens.TV.Radius.tileWide)
    /** The Play button (tvOS `SwiftlyButtonStyle.radius(.play)` = `TV.Radius.button`, 24 pt); a labelled grey button keeps `corner`. */
    val cornerButton = tvDp(de.paulherter.swiftly.design.SwiftlyTokens.TV.Radius.button)
    /** Badges and tags on a tile. */
    val cornerSmall = tvDp(DesignTokens.Tv.RADIUS_SMALL)
    /** A free-standing surface or panel: action panel, sheet. */
    val cornerArea = tvDp(DesignTokens.Tv.RADIUS_CARD)
    /** Not a scale step but a placeholder bar (`Ladefeld`). */
    val cornerBar = TvSpec.cornerBar
    const val gridColumns = 7
    /** 40 pt (was 50): the posters keep 208 pt, so the 7 columns are 1696 pt wide and the grid sits left at 80. */
    val gridColumn = 20.dp
    /** Row 1 top 324, row 2 top 728 on tvOS: 44 pt under the caption. */
    val latticeRow = tvDp(44f)

    /**
     * **The focus scale: three steps, by the size of the item.**
     *
     * The criterion is **how far the outline moves**, not the percentage: 8 percent is two dp on a
     * 30 dp profile circle but thirty on a 380 dp wide row. The **longest side** is measured, and the
     * growth should land in the same range everywhere (about 3 to 13 dp, half the tvOS values):
     *
     *     focusMagnifierSmall   1.10   up to 60 dp     profile circle 30, icon button 44
     *     focusMagnifier        1.06   60 to 250       chip 90, button 125, poster 156, landscape tile 224
     *     focusMagnifierWide   1.03   from 250        bar row 310, device row 380
     *
     * Small items grow more, large ones less. No parallax, no flash: Apple's version jumps
     * further and visually pushes the neighbors away in a dense row. The only shadow is `lift`.
     */
    const val focusMagnifierSmall = TvSpec.focusMagnifierSmall
    const val focusMagnifier = TvSpec.focusMagnifier
    const val focusMagnifierWide = TvSpec.focusMagnifierWide
    /** Tiles (`TileStyle` size .tv on tvOS): they grow like a small thing so one stands out among equal neighbours. */
    const val focusMagnifierTile = TvSpec.focusMagnifierTile
    /** The edge of light inside a focused tile's picture (`tvFocusLight`): white, `tileRimTop` (8 %) fading to `tileRimBottom` along the diagonal, 1.5 pt wide, as `SwiftlyTileTVFocus` (soft) on tvOS. */
    val focusRim = TvSpec.tileRim
    val focusRimTop = Color.White.copy(alpha = TvSpec.tileRimTopOpacity)
    val focusRimBottom = Color.White.copy(alpha = TvSpec.tileRimBottomOpacity)
    val focusArea = Color.White.copy(alpha = TvSpec.focusAreaOpacity)
    /**
     * **A focused white pill does not grow, and its white is calmer** („Die müssen nicht noch größer werden … das Weiß
     * könnte man ein ganz bisschen abdimmen“). Both values live in `tv-spec.json` (`focusPillMagnifier` 1.0, `focusPillWhite` 0.88)
     * and Apple TV reads the same two.
     * **The rule: whatever shows focus as white (pill, button, chip, key, row, season title, menu row, settings row, the white ring of a sign-in circle) uses
     * `focusPillMagnifier`; only things whose focus is the picture itself (posters, cast/watcher/profile avatars, look tiles, accent dots) keep the growth above.**
     */
    const val focusPillMagnifier = TvSpec.focusPillMagnifier
    val focusWhite = Color.White.copy(alpha = TvSpec.focusPillWhiteOpacity)
    /** `.easeOut(duration: 0.14)`. */
    val focusCurve = TvSpec.focusCurve
    const val focusDuration = TvSpec.focusMs
    /** Page scroll when switching sections (`TvSections`): calmer than the magnification, same curve. */
    const val sectionDuration = 300

    // MARK: Type: the phone scale, halved from the TV scale
    //
    // The tvOS scale is double the iPhone scale and an Android TV lays out in half the tvOS points,
    // so the numbers (and the tokens) are the same.

    // **Own TV scale.** Since the phone's 1.1 foundation (titleLarge 34, rail 20 semibold) `Theme` is no
    // longer exactly half of the TV scale, so the TV states its levels itself: tvOS value / 2.
    /** A page's heading: tvOS `Theme.titleLarge`, 48 pt bold without tracking. */
    val titleLarge = Theme.titleLarge.copy(fontSize = 24.sp, letterSpacing = 0.sp)
    /** One character of a sign-in code in its own box (Quick Connect, Plex). */
    val codeLetter = titleLarge.copy(fontSize = 28.sp, fontWeight = FontWeight.SemiBold)
    /** A subpage's heading: tvOS `Theme.subpageTitle`, the token `text.title-subpage` (48 bold) with its tracking. */
    val subpageTitle = Theme.subpageTitle.copy(fontSize = 24.sp, fontWeight = FontWeight.Bold,
        letterSpacing = (DesignTokens.Tv.TEXT_TITLE_SUBPAGE_TRACKING / 2f).sp)
    /** Mirrors the `HeaderInfo` title, one step above the page headings: tvOS `titleHero`, 56 pt / `lockTitle` -0.8. */
    val infoTitle = Theme.titleLarge.copy(fontSize = 28.sp, letterSpacing = (-0.4).sp)
    /** Mirrors the `HeaderInfo` second line (episode title): 30 pt / 600 on tvOS. */
    val infoSecondRow = Theme.listTitle.copy(fontSize = 15.sp, fontWeight = FontWeight.SemiBold)
    /** Info-row chip text: 24 pt / 500. */
    val mark = Theme.small.copy(fontSize = 12.sp, fontWeight = FontWeight.Medium)
    /** The header's facts line ("2015 · Drama"): tvOS `markFont`, labelTile 13 at the TV step (26 pt), regular. */
    val facts = Theme.small.copy(fontSize = 13.sp, fontWeight = FontWeight.Normal, letterSpacing = 0.sp)
    /** Row headings: `SwiftlyRailHeader.titleToken` on tvOS = `heading.rail` (size and tracking) at the TV factor, 40 pt / semibold. */
    val rail = Theme.rail.copy(fontSize = 20.sp, fontWeight = FontWeight.SemiBold, letterSpacing = (-0.06).sp,
        // The smaller face sat 5 px higher in the same line box than the 22 sp bold one; tvOS's heading baseline is 5 px lower (Home: 584 vs 579).
        baselineShift = androidx.compose.ui.text.style.BaselineShift(-0.125f))
    /** The heading above a group on search, licences and sign-in (tvOS `GroupsTitle`): the row heading with `Theme.lockRail`. */
    val groupTitle = rail.copy(letterSpacing = (-0.264).sp)
    val categoryLarge = Theme.categoryLarge
    /** The label of a button and the row of a list. */
    val button = Theme.listTitle
    /** The Play button's own step (tvOS `SwiftlyButton(.play)`, pt / 2): label.primary 34 pt, 78 high, 42 padding. */
    val playLabel = Theme.listTitle.copy(fontSize = 17.sp, fontWeight = FontWeight.SemiBold, letterSpacing = 0.15.sp)
    val playHeight = tvDp(Look.playHeight)
    val playInner = 21.dp
    val playGlyph = 12.75.dp
    /** The symbol of the round buttons beside Play (tvOS `.icon(size: .large)`, 33 pt); they are as tall as Play. */
    val roundGlyph = 16.5.dp
    /** The symbol of a compact round button (tvOS `iconGlyphSmall` at the TV step, 24 pt). */
    val compactGlyph = tvDp(24f)
    val playGlyphGap = 6.dp
    val body = Theme.body
    /** Running text of more than one line: the line of `body` plus tvOS `descriptionPadding` (6 pt), 44 pt from line to line. */
    val flowText = body.copy(lineHeight = 22.sp)
    /** tvOS `Theme.tile`: 26 pt regular. */
    val tile = Theme.tile.copy(fontWeight = FontWeight.Normal)
    /** The word of a chip or capsule: 26 pt semibold, no tracking. */
    val chipLabel = Theme.tile.copy(fontWeight = FontWeight.SemiBold, letterSpacing = 0.sp)
    /** The caption under a tile: tvOS `SwiftlyTileCaption`, `label.tile` (13, regular) at the TV step, not the medium weight the buttons use. */
    val tileCaption = Theme.tile.copy(fontWeight = FontWeight.Normal, letterSpacing = 0.11.sp)
    /** The quiet line under it: `caption.small` (13, regular, tracking 0.09, tabular digits) at the TV step, 26 pt; the Apple TV draws it at 181 of 255 (`textTertiary` through its renderer), the old `fontVeryQuiet` gave 152. */
    val tileSubline = Theme.small.copy(fontSize = 13.sp, fontWeight = FontWeight.Normal, letterSpacing = 0.09.sp, fontFeatureSettings = "tnum")
    val tileSublineColor = Color(0xFFB5B5B7)
    /** The focused tile title: 26 pt / 600. */
    val tileFocused = Theme.tile.copy(fontWeight = FontWeight.SemiBold)
    val small = Theme.small
    val badge = Theme.badge

    // Caption under a tile (tvOS `SwiftlyTileCaption`, fixed lines, pt / 2): 8 under the picture, two lines of 16, 2 between them.
    val captionTop = 8.dp
    val captionLine = 16.dp
    private val captionBox = androidx.compose.ui.text.style.LineHeightStyle(
        androidx.compose.ui.text.style.LineHeightStyle.Alignment.Center, androidx.compose.ui.text.style.LineHeightStyle.Trim.None)
    /** The same two styles set to exactly [captionLine], so the slot never cuts a descender. */
    val tileCaptionFixed = tileCaption.copy(lineHeight = 16.sp, lineHeightStyle = captionBox)
    val tileSublineFixed = tileSubline.copy(lineHeight = 16.sp, lineHeightStyle = captionBox)
    val captionDrop = TvSpec.tileCaptionDrop
    /** A tab in the glass bar (tvOS `SwiftlyTopTabTV`): glyph and name in a capsule, the bar's inset lower than the bar. */
    val tabHeight = tvDp(Look.tabHeight)
    val tabLeading = tvDp(Look.tabLeading)
    val tabTrailing = tvDp(Look.tabTrailing)
    val tabGlyph = tvDp(Look.tabGlyph)
    val tabGlyphGap = tvDp(Look.tabGap)
    val tabLabel = Theme.listTitle.copy(fontSize = (Look.tabLabel / 2).sp, fontWeight = FontWeight.SemiBold, lineHeight = (Look.tabLine / 2).sp, letterSpacing = 0.sp)
    /** Badge, bookmark and profile on the right: their own tighter gap. */
    val headerGroupGap = tvDp(Look.barSideGap)
    /** The card of a settings group (the token colour, not the phone's `Theme.groupsArea`). */
    val groupsArea = Color(DesignTokens.Palette.SURFACE_GROUP)
    /** `border.edge`: the 1 dp edge of a floating panel or menu. */
    val edge = Color(DesignTokens.Palette.BORDER_EDGE)
    /** `border.hairline`: the separator between rows of a menu. */
    val hairline = Color(DesignTokens.Palette.BORDER_HAIRLINE)
    /** Info-row chip (`ProofMark`): 44 high, 16 padding, symbol 20, gap 8, between chips 12. */
    val markHeight = 22.dp
    val markCharacter = 10.dp
    val markInner = 8.dp
    val markCharacterSpacing = 4.dp
    val detailsSpacing = 8.dp
    /** The tinted badge of the info row (rating, age rating; tvOS `SwiftlyBadge(.tinted)`, pt / 2). It is 1 dp taller each way than the row's
     *  22 dp slot, which measures it unbounded and centred, so nothing below moves. */
    val badgeHeight = 24.dp
    /** The tiles of the facts line: as round for their height as the buttons under them. */
    val cornerFact = tvDp(Look.fact)
    val badgeInner = 10.dp
    val badgeGlyph = 13.dp
    val badgeGlyphGap = 6.dp
    val badgeInk = Color(DesignTokens.Palette.TEXT_SECONDARY)
    /** Title to facts: 22 pt (tvOS `detailsPadding` = `Spacing.sm` at the TV step); measured against tvOS on 16.12., the facts line stood 4 dp high at 7. */
    val detailsPadding = 11.dp
    /** Title line 62, detail block left 80 / top 180 / width 1040, buttons 44 under the text. */
    /**
     * The title line is 62 pt (31 dp) on tvOS, but the Android line box of the 28 sp title is 32 sp: a single-line `Text` in a slot
     * shorter than its line box is clipped at the slot, which cut the tails of g, y, p and q („das Y … ist einfach
     * abgeschnitten“). The slot takes the descender (0.236 em of Onest = 6.6 dp) with 3 dp more, and `detailsPadding` gives the same
     * 3 dp back, so the picture does not move.
     */
    val titleSlot = 34.dp
    val detailTop = 90.dp
    val detailWidth = 520.dp
    val spacingAboveButtons = 16.dp
    /** Facts to description, the same on Start and on a detail page (tvOS `Theme.descriptionGap`, 28 pt, set against the Android line box). */
    val descriptionGap = 15.dp
    /** The "Regie" line of a film: one line of `facts`. */
    val directorHeight = 16.dp
    /** "Wer schaut?": the title's top edge, and from there to the pictures (tvOS `ProfilePickerView`). */
    val pickerTop = tvDp(300f)
    val pickerPictures = tvDp(118f)
    /** Between the chip row and the grid below: 48 pt. */
    val capsuleRailPadding = 24.dp

    // MARK: Kopfauskunft: shared by Home, movie and series

    /** Mirrors `Theme.descriptionHeight(_:)`: design body 30 pt at line height 1.45 = 43.5 pt per line. */
    fun descriptionHeight(rows: Int): Dp = (rows * 21.75f).dp

    /** The episode title above the info row: 44 pt. */
    val secondRowHeight = 22.dp

    /**
     * Mirrors `Theme.infoHeight(secondLine:)`. **Computed, not set**, so `HeaderInfo` has the same
     * total height on Home and detail: title slot 62 + second line 44 (only if present) + 20 + chip 44 +
     * 22 + two description lines (tvOS pt / 2).
     */
    fun infoHeight(secondLine: Boolean): Dp =
        titleSlot + (if (secondLine) secondRowHeight else 0.dp) + detailsPadding + markHeight + 9.dp + descriptionHeight(2)

    /**
     * What a detail header keeps below its button row (tvOS `DetailHeader.shell`: `railGap - railsHeaderPadding` = 48 pt), less the
     * 14 dp by which the Android strip's own top padding exceeds tvOS's rail header padding, and the 2.5 dp the row names
     * stand lower in their line box: "Besetzung" of a film was measured on tvOS's line.
     */
    val detailGapBelow = tvDp(de.paulherter.swiftly.design.SwiftlyTokens.TV.Spacing.railGap - 24f) - 14.dp - 2.5.dp

    /**
     * Head zone of a detail page: `Theme.heroHeightDetail` (180 + info + 44 + 76 + 105 - 24 = 616 pt = 308 dp)
     * minus the 14 dp by which the Android strip's own top padding (railsSpacing - railsPadding = 26) exceeds
     * tvOS's `railsHeaderPadding` (12), so the first row heading lands at the design's 640 pt (320 dp).
     */
    val heroHeightDetail: Dp = detailTop + infoHeight(false) + spacingAboveButtons + headerButtonRow + 52.5.dp - 12.dp - 14.dp

    /** `.easeOut(duration: 0.3)`: same curve as `focusCurve`, here for `inFade` on movie and
     *  series pages (`TvDetail`, `TvSeries`): the head is there at once, the rest fades in. */
    val showCurve = focusCurve
    const val showDuration = TV_REVEAL_MS

    /** Mirrors `MainView.barPresent` on tvOS, `.easeInOut(duration: 0.26)`. The top bar gives way when a
     *  subpage opens and returns on back, see `TvMain`. */
    val barCurve = TvSpec.easeInOutCurve
    const val barDuration = 260
}

/**
 * The fade-in when a page appears (`inFade` on tvOS): 0 to 1 over `showDuration` with
 * `showCurve`, restarted every time `key` changes.
 *
 * **Why not plain `animateFloatAsState` + `LaunchedEffect { inFade = true }`:** the animation
 * was invisible on the emulator, the buttons just popped in. Two causes: (1) the value was read in
 * composition (`Modifier.alpha(value)`), so every animation frame recomposed the **whole** detail
 * page; (2) the animation started in the frame right after the first build, exactly the expensive
 * frames in which the page sets up rows, images and focus. The animation runs on the clock, so the
 * 300 ms were over before a calm frame came. Now: wait for two drawn frames (the page stands at
 * alpha 0), then animate, and read the value only in the draw phase (`graphicsLayer`, see
 * `Modifier.tvInFade`), so there is no recomposition per frame.
 */
@Composable
fun rememberTvFadeIn(key: Any?, ready: Boolean = true): androidx.compose.runtime.State<Float> {
    val value = remember(key) { androidx.compose.animation.core.Animatable(0f) }
    // `ready`: only fade in once the content is there (movie page: everything below the head arrives at once).
    LaunchedEffect(key, ready) {
        if (!ready || value.value == 1f) return@LaunchedEffect
        withFrameNanos { }
        withFrameNanos { }
        value.animateTo(1f, tween(TvTheme.showDuration, easing = TvTheme.showCurve))
    }
    return value.asState()
}

/** Alpha from a fade-in, read only while drawing; see `rememberTvFadeIn`. */
fun Modifier.tvInFade(opacity: () -> Float): Modifier = this.graphicsLayer { alpha = opacity() }

/** True on a title page opened from the root of Start: its rows come up from below while Start's fade away (tvOS `entersAfterHeader(rises:)`). */
val LocalTvRises = compositionLocalOf { false }

/** [tvInFade] for what is new below a title page's header: from Start it also rises by 48 pt; with "Reduce motion" it only fades. */
@Composable
fun Modifier.tvEnters(opacity: () -> Float): Modifier {
    val rises = LocalTvRises.current && !motionReduced()
    return this.graphicsLayer {
        alpha = opacity()
        translationY = if (rises) (1f - alpha) * tvDp(48f).toPx() else 0f
    }
}

/** A spec animation: the given time and curve, or the short linear one under "Reduce motion"
 *  (tvOS: `Theme.motion(_:)`). */
@Composable
fun <T> tvTween(ms: Int, easing: androidx.compose.animation.core.Easing = TvSpec.focusCurve):
        androidx.compose.animation.core.FiniteAnimationSpec<T> =
    if (motionReduced()) tween(TvSpec.reducedMs, easing = androidx.compose.animation.core.LinearEasing)
    else tween(ms, easing = easing)

/** The calm surface of a focused row. **Switches at once, never fades** (TV focus rule 1: a cross-faded fill read as
 *  "kurz schwarz und dann wieder hell"); only `FocusArea`'s scale glides. tvOS: `SwiftlyRowTVStyle`. */
fun tvFocusSurface(focus: Boolean): Color =
    if (focus) TvTheme.focusArea else Color.Transparent

/** A row of a pick list (tvOS `.tvRow()`, `SwiftlyPlainRowTV`): white with dark type in focus, one weight in both states. */
internal fun tvRowSurface(focus: Boolean): Color = if (focus) TvTheme.focusWhite else Color.Transparent
internal fun tvRowInk(focus: Boolean, rest: Color = Theme.font): Color = if (focus) Theme.reason else rest
internal fun tvRowQuiet(focus: Boolean): Color = if (focus) Theme.reason.copy(alpha = 0.7f) else Theme.fontQuiet

/**
 * **What focus adds to a tile's picture** (`SwiftlyTileTVFocusLight` on tvOS): the edge of light inside the picture's shape.
 * There is no sheen or sweep of any kind: tvOS has none ("Dieser komische Glanzeffekt ... Kann die nicht weg?").
 * Put it on the picture after its `clip`. Values from `tv-spec.json`.
 */
fun Modifier.tvFocusLight(on: Boolean, shape: Shape): Modifier = composed {
    val calm = motionReduced()
    val light by animateFloatAsState(if (on) 1f else 0f, if (calm) Motion.fadeReduced() else tween(TvTheme.focusDuration, easing = TvTheme.focusCurve), label = "focusRim")
    drawWithCache {
        val width = TvTheme.focusRim.toPx()
        val outline = shape.createOutline(Size(size.width - width, size.height - width), layoutDirection, this)
        val rim = Brush.linearGradient(listOf(TvTheme.focusRimTop, TvTheme.focusRimBottom), start = Offset.Zero, end = Offset(size.width, size.height))
        onDrawWithContent {
            drawContent()
            if (light > 0f) translate(width / 2, width / 2) { drawOutline(outline, rim, alpha = light, style = Stroke(width)) }
        }
    }
}

/** The ground of every menu and panel. */
fun Modifier.tvMenuGlass(shape: androidx.compose.ui.graphics.Shape): Modifier =
    // A menu lies over sharp pictures and words, which no blur softens on the TV: a nearly closed ground under the same glass.
    this.clip(shape).background(Theme.reason.copy(alpha = 0.9f)).tvGlass(de.paulherter.swiftly.design.parts.SwiftlyGlass.Level.Knopf, shape)

/**
 * **The glass of the TV** is the one shared glass (`swiftlyGlass`, twin of Glass.swift): the tint, the multiply, the darken cap and
 * the light breath over the page, the rim at the TV's width (2 pt, halved). The TV page has no blur source, so the shared glass
 * draws no blur there and takes the tint at its true strength (it reads the device, `SwiftlyDevice.Tv`).
 */
fun Modifier.tvGlass(level: de.paulherter.swiftly.design.parts.SwiftlyGlass.Level, shape: androidx.compose.ui.graphics.Shape, rim: Boolean = true): Modifier =
    this.swiftlyGlass(level, shape, rim = rim)

/**
 * **Keeps the tab bar's band free of scrolled content** (tvOS: the results column ends at the bar's lower edge, `SearchView.results`):
 * what scrolls above [clearUntil] fades out over [fade] (the tvOS soft edge: [Modifier.tvFadeUnderBar] callers pass 35 dp below the bar's lower edge) instead of running under the tab labels. [clearUntil] is measured from the
 * top of the modified box, which must start at the screen's top. The top veil (`SwiftlyEdgeBlur`) still lies under the bar.
 */
fun Modifier.tvFadeUnderBar(clearUntil: Dp, fade: Dp = 59.dp): Modifier =
    this.graphicsLayer { compositingStrategy = androidx.compose.ui.graphics.CompositingStrategy.Offscreen }.drawWithContent {
        drawContent()
        val end = clearUntil.toPx()
        val start = (end - fade.toPx()).coerceAtLeast(0f)
        // The shape of tvOS's soft scroll edge, measured on the Apple TV (1080p, tile colour against its unfaded colour): coverage 0.33 /
        // 0.56 / 0.76 / 0.91 / 1.0 at 16 / 42 / 66 / 90 / 108 px below the fade's start, about `u^0.65`: it rises fast and eases out, so a
        // row scrolled under the bar is clearly dimmed where the bar ends and whole only below it.
        val steps = 8
        val stops = Array(steps + 1) { i ->
            val u = i / steps.toFloat()
            val position = ((start + u * (end - start)) / end.coerceAtLeast(1f)).coerceIn(0f, 1f)
            position to Color.Black.copy(alpha = Math.pow(u.toDouble(), 0.65).toFloat())
        }
        drawRect(Brush.verticalGradient(0f to Color.Transparent, *stops, startY = 0f, endY = end),
                 size = androidx.compose.ui.geometry.Size(size.width, end), blendMode = androidx.compose.ui.graphics.BlendMode.DstIn)
        // Everything below the fade stays as it was.
    }

/** Which sections stand scrolled under the tabs (`LibraryScroll` on tvOS); the soft shade shows only then. Pages report with [TvShadesTabs]. */
internal object TvLibraryScroll {
    var scrolled by mutableStateOf(emptySet<TvSection>()); private set
    /** By section: the page that fades out must not take the shade of the one that came. */
    fun set(section: TvSection, on: Boolean) { scrolled = if (on) scrolled + section else scrolled - section }
}

/** The tabs over [section] get their shade while [under] holds (tvOS `shadesTabs(_:)`); `null` for a page without tabs above it. */
@Composable
internal fun TvShadesTabs(section: TvSection?, under: () -> Boolean) {
    val now by androidx.compose.runtime.rememberUpdatedState(under)
    LaunchedEffect(section) { if (section != null) androidx.compose.runtime.snapshotFlow { now() }.collect { TvLibraryScroll.set(section, it) } }
    androidx.compose.runtime.DisposableEffect(section) { onDispose { if (section != null) TvLibraryScroll.set(section, false) } }
}

/**
 * A focusable surface with magnification; `TileStyle`, `ThemedButtonStyle` and `TabStyle` share it.
 * **No glow, no ring; the only shadow is `lift`** (black 12 %, blur 3 dp, y 1 dp, focused only; tvOS
 * values halved). Heavier shadows looked muddy in a row with six neighbors.
 *
 * **Carries its own `FocusRequester`** and reports to `FocusRemember` when triggered, so a panel or
 * sheet opened from this surface can hand focus back on close. tvOS leaves the trigger in place and
 * focus stays there by itself; Compose needs this detour (see `FocusRemember`, `LocalWithinPanel`).
 */
@OptIn(androidx.compose.foundation.ExperimentalFoundationApi::class)
@Composable
fun FocusArea(modifier: Modifier = Modifier, magnifier: Float = TvTheme.focusMagnifier, focusChanged: (Boolean) -> Unit = {},
                 /** Menu key or long OK: the tile menu (`tileMenuPanel`). */
                 lengthy: (() -> Unit)? = null,
                 /** The one shadow of the TV system (`lift`): posters only; tabs, buttons, chips and rings have none. */
                 lift: Boolean = false,
                 /** Corner of the lift shadow's shape: tile 9 dp, button 8 dp, capsule/circle 100 dp. */
                 liftCorner: Dp = TvTheme.cornerTile,
                 /** Buttons and chips give way while OK is down (tvOS `pressScale`); tiles and rows do not. */
                 press: Boolean = false,
                 perform: () -> Unit, content: @Composable BoxScope.(focus: Boolean) -> Unit) {
    var focusNow by remember { mutableStateOf(false) }
    // **The look of focus** follows focus, except while the layer or sheet this stands in fades out (`LocalFocusHold`): then it stays
    // as it was, so the pill leaves with its content and not one frame before it.
    val hold = de.paulherter.swiftly.design.LocalFocusHold.current
    var focus by remember { mutableStateOf(false) }
    LaunchedEffect(hold) { if (!hold) focus = focusNow }
    // **"Reduce motion" applies here too**: focus stays visible, only the curve becomes short and
    // linear, as on the phone (`Theme.focusAnimation` on tvOS).
    val calm = motionReduced()
    val mass by animateFloatAsState(if (focus) magnifier else 1f,
        if (calm) Motion.fadeReduced() else tween(TvTheme.focusDuration, easing = TvTheme.focusCurve), label = "lupe")
    val touches = remember { MutableInteractionSource() }
    val down by touches.collectIsPressedAsState()
    // In at once, out with the press role (tvOS: motion instant / press); nothing under "Reduce motion".
    val give by animateFloatAsState(if (press && down && !calm) TvSpec.pressScale else 1f,
        if (down) androidx.compose.animation.core.snap() else
            de.paulherter.swiftly.design.motion(de.paulherter.swiftly.design.SwiftlyMotion.Role.Press), label = "press")
    val ownFocus = remember { FocusRequester() }
    /** Where the surface lies at rest, for a panel that opens at it. */
    val place = remember { arrayOf(androidx.compose.ui.unit.IntRect.Zero) }
    val withinPanel = LocalWithinPanel.current
    val report = { FocusRemember.lastOne = ownFocus; FocusRemember.lastPlace = place[0] }
    val lock = LocalFocusLockState.current
    /** The held OK has already opened the menu — repeats and the release no longer belong to the click. */
    val longPressed = remember { booleanArrayOf(false) }
    Box(modifier
            .focusProperties { if (lock.value) canFocus = false }
            .focusRequester(ownFocus)
            .onFocusChanged { if (focusNow != it.isFocused) { focusNow = it.isFocused; if (it.isFocused) FocusRemember.current = ownFocus; if (!hold) focus = it.isFocused; focusChanged(it.isFocused) } }
            .onGloballyPositioned { c ->
                val at = c.positionInRoot()
                val x = at.x.toInt(); val y = at.y.toInt()
                place[0] = androidx.compose.ui.unit.IntRect(x, y, x + c.size.width, y + c.size.height)
            }
            .graphicsLayer {
                scaleX = mass * give; scaleY = mass * give
                if (focus && lift) {
                    shadowElevation = 3.dp.toPx()
                    ambientShadowColor = Color.Black.copy(alpha = 0.12f)
                    spotShadowColor = Color.Black.copy(alpha = 0.12f)
                    shape = smoothRoundedShape(liftCorner)
                    clip = false
                }
            }
            .then(if (lengthy == null) Modifier else Modifier.onPreviewKeyEvent { e ->
                // **Long OK by hand.** `combinedClickable` (Compose 1.7) knows the long press only for touch; a held
                // OK on the remote fired the click on release and started the episode. Android reports the held
                // button as a repeat with `FLAG_LONG_PRESS` (measured on a TCL TV: after 400 ms) — then the menu,
                // and the rest of the press does not count. Remotes without a menu key reach the menu only this way.
                val n = e.nativeKeyEvent
                if (n.keyCode == android.view.KeyEvent.KEYCODE_DPAD_CENTER || n.keyCode == android.view.KeyEvent.KEYCODE_ENTER ||
                    n.keyCode == android.view.KeyEvent.KEYCODE_NUMPAD_ENTER) {
                    if (e.type == androidx.compose.ui.input.key.KeyEventType.KeyDown) {
                        if (n.repeatCount == 0) { longPressed[0] = false; return@onPreviewKeyEvent false }
                        if (longPressed[0]) return@onPreviewKeyEvent true
                        if (n.isLongPress || n.eventTime - n.downTime >= android.view.ViewConfiguration.getLongPressTimeout()) {
                            longPressed[0] = true
                            report()
                            KeysLock.afterLongPress()
                            lengthy()
                            return@onPreviewKeyEvent true
                        }
                        return@onPreviewKeyEvent false
                    }
                    if (e.type == androidx.compose.ui.input.key.KeyEventType.KeyUp && longPressed[0]) {
                        longPressed[0] = false
                        return@onPreviewKeyEvent true
                    }
                    return@onPreviewKeyEvent false
                }
                // **The remote's menu key** opens the tile menu, like a long press.
                if (e.key != androidx.compose.ui.input.key.Key.Menu) return@onPreviewKeyEvent false
                if (e.type == androidx.compose.ui.input.key.KeyEventType.KeyDown && e.nativeKeyEvent.repeatCount == 0) {
                    report()
                    KeysLock.afterLongPress()
                    lengthy()
                }
                true
            })
            .combinedClickable(touches, null,
                onLongClick = lengthy?.let { l -> { report(); KeysLock.afterLongPress(); l() } },
                onClick = {
                // Not inside an open panel: otherwise a selection row *in* it would overwrite the way back to the
                // row that opened it.
                if (!withinPanel) report()
                perform()
            })) {
        content(focus)
    }
}

/**
 * Who opened a panel or sheet, so `TvPanel`/`TvWiedergabeblatt`/`TvFolgenblatt` return focus there
 * on close (selection **or** back) instead of leaving it to Compose's arbitrary focus search (which
 * would otherwise land on, say, the first focusable element of the page).
 */
object FocusRemember {
    var lastOne: FocusRequester? = null
        set(value) { field = value; setAround = android.os.SystemClock.elapsedRealtime() }
    private var setAround = 0L

    /** Whatever holds the focus now, for a page of its own over everything (the Discord notice) to give it back. */
    var current: FocusRequester? = null

    /** True while [backGive] asks for the trigger: a column that sends every way in to one row lets this one through. */
    var givingBack = false
        private set

    /** Where the trigger lay when it was pressed (root pixels), for a panel that opens under or beside it. */
    var lastPlace = androidx.compose.ui.unit.IntRect.Zero

    /**
     * **The player's trigger**: the tile, episode or button playback was started from. The player
     * runs in its own activity and clears `letzter` there; `TvMain` therefore remembers it here
     * before starting and restores focus after closing. Only a fresh click counts: a start without a
     * click (Watch Next, remote control) would otherwise hit a stale button of another page.
     */
    var prePlayer: FocusRequester? = null

    fun playerStarted() {
        prePlayer = lastOne.takeIf { android.os.SystemClock.elapsedRealtime() - setAround < 3000 }
    }

    /** Where focus went back to after the player; the return strip hands it back there. */
    var postPlayer: FocusRequester? = null

    fun playerTo() {
        val target = prePlayer ?: return
        prePlayer = null
        postPlayer = target
        val met = target.findsTarget()
        AppLog.writeOut("[Fokus] nach dem Player ${if (met) "zurück am Auslöser" else "Auslöser nicht mehr da"}")
    }

    /** Requests the remembered trigger back, otherwise `substitute` (if given), and then forgets it so a
     *  later close without a new trigger does not hit the same button. */
    fun reclaim(substitute: FocusRequester? = null) {
        val target = lastOne
        lastOne = null
        val met = target != null && target.findsTarget()
        if (!met) substitute?.let { runCatching { it.requestFocus() } }
    }

    /**
     * Call **before** closing, while the panel still exists. When Compose removes a focused node,
     * focus falls at once to the first focusable node of the window (on the profile page the "+" in
     * the account strip); a later `reclaim` only fetches it afterwards, and that
     * intermediate stop flashed. If focus is already on the trigger when the panel disappears,
     * there is nothing to fall from.
     *
     * The marker stays: if a panel row selects the next panel right away, the same trigger still
     * applies. For that the panel must release its exit (`exit`), see `TvPanel`.
     */
    fun backGive(substitute: FocusRequester? = null): Boolean {
        val target = lastOne
        givingBack = true
        try { if (target != null && target.findsTarget()) return true } finally { givingBack = false }
        return substitute != null && substitute.findsTarget()
    }
}

/** True inside an open panel/sheet (`TvPanel`, `TvWiedergabeblatt`, `TvFolgenblatt`): a clicked
 *  `FocusArea` there does not count as a trigger for `FocusRemember`, otherwise the last selected
 *  row would always be the "trigger". */
val LocalWithinPanel = compositionLocalOf { false }

/**
 * The page behind the profile picker. A `focusProperties { canFocus = false }` on a parent does not
 * reach the `focusGroup()`s inside the page (the walk up stops at the first focus target), so every
 * `FocusArea` takes the lock itself.
 */
val LocalFocusLocked = compositionLocalOf { false }

/** The same lock as a state every `FocusArea` reads for itself; set together with [LocalFocusLocked] by [TvFocusLock]. */
private val LocalFocusLockState = staticCompositionLocalOf<State<Boolean>> { object : State<Boolean> { override val value = false } }

/**
 * **Locks all of [content] at once.** The value of [LocalFocusLocked] reaches the tiles of a lazy row one after the other. While it
 * did, the focus ran from every tile that was just shut to the next one still open, and the page took the last stop for the tile the
 * user had left: back from a title the focus was on another tile (F-550). The state is set before the first tile is asked.
 */
@Composable
fun TvFocusLock(locked: Boolean, content: @Composable () -> Unit) =
    CompositionLocalProvider(LocalFocusLocked provides locked, LocalFocusLockState provides rememberUpdatedState(locked), content = content)

/**
 * Mirrors `ThemedButtonStyle`: the focused version is the iPhone primary button character for character,
 * white with dark text. 10 % white when unfocused.
 *
 * **`released`: dimmed, not translucent** (`ThemedButtonStyle.foreground`/`background` when
 * `!released`): same reasoning as tvOS, white at 40 percent would look like a button that is
 * still waiting. Defaults to `true`, so no existing call breaks.
 */
@Composable
fun TvButton(text: String?, symbol: Glyph? = null, modifier: Modifier = Modifier, height: Dp = TvTheme.buttonHeight,
            released: Boolean = true, symbolToText: Boolean = false, description: String? = text, active: Boolean? = null,
            /** Menu key or long OK: the tile menu (`tileMenuPanel`). */
            lengthy: (() -> Unit)? = null,
            focusChanged: (Boolean) -> Unit = {},
            /** A text link: no surface at rest, the accent as ink (the "Erweitert" link of the sign-in pages). */
            quiet: Boolean = false,
            /** The surface fills the width its modifier gives (the full-width primary button of the sign-in pages). */
            wide: Boolean = false,
            /** The Play button (tvOS `.play` mode): its own radius, height and label size. */
            play: Boolean = false,
            /** The main button of a status page (tvOS `.primary`, `.large`): Play's corners, padding and label, a step taller. */
            primary: Boolean = false,
            /** How far the title was watched: a 3 pt line along the button's lower edge (tvOS `.play(progress:)`). */
            progress: Double? = null,
            /** The words are not known yet: they hold the button's width and are not drawn. */
            wordsPending: Boolean = false, perform: () -> Unit) {
    val watchedTo = Theme.accent
    // The player's own buttons keep the corners and heights they have (the film player does not change its look).
    val film = LocalSwiftlyOverVideo.current
    val round = if (film) (if (play || primary) TvTheme.cornerButton else TvTheme.corner) else if (play || primary) TvTheme.cornerPlay else TvTheme.cornerGrey
    val tall = if (primary) TvTheme.statusButtonHeight else if (play) TvTheme.playHeight else height
    val main = play || primary
    // **Icon-only buttons** (no visible text) still need a description for TalkBack; `description`
    // falls back to `text` where both coincide.
    FocusArea(modifier.semantics {
            role = Role.Button
            active?.let { selected = it }
            if (text == null) description?.let { contentDescription = it }
        }, magnifier = TvTheme.focusPillMagnifier, focusChanged = focusChanged, lengthy = lengthy, lift = true, press = true,
        // A symbol alone is a circle (tvOS `SwiftlyButton` `.icon(size: .large)`): the lift follows the shape.
        liftCorner = if (text == null) tall / 2 else round,
        perform = { if (released) perform() }) { focus ->
        // A set symbol (watchlist, watched) is the accent at rest (tvOS `.icon(on:)`), dark on the focus white like every other.
        // A symbol alone stands on the same glass as a labelled button, at every size (tvOS `.icon`, filled).
        // On the shared glass the word and the symbol are pure white (`text.on-glass`); a tinted one keeps its accent.
        val onGlass = released && !focus && !quiet
        // Locked (tvOS `wholeOpacity`): the white Play button falls back to the grey fill with a very quiet word, a grey button keeps its
        // colours and fades as a whole.
        val color = when {
            !released -> if (main) Theme.fontVeryQuiet else if (quiet) Theme.accent else Theme.fontText
            focus -> Theme.reason
            quiet || (active == true && text == null) -> Theme.accent
            else -> de.paulherter.swiftly.design.SwiftlyTokens.Colors.textOnGlass.color
        }
        val shape = if (text == null) CircleShape else smoothRoundedShape(round)
        Row(Modifier.height(tall).then(if (text == null) Modifier.width(tall) else if (wide) Modifier.fillMaxWidth() else Modifier)
                .then(if (released || main) Modifier else Modifier.alpha(de.paulherter.swiftly.design.SwiftlyTokens.State.disabledOpacity))
                .clip(shape)
                // tvOS `tvGlass`: a grey button at rest is the shared glass (`.knopf`), white only in focus.
                // "Abspielen" at rest stands on a page's own picture or colour: the lighter glass.
                .then(if (onGlass && main && !film) Modifier.swiftlyCoverGlass(shape)
                      else if (onGlass) Modifier.tvGlass(de.paulherter.swiftly.design.parts.SwiftlyGlass.Level.Knopf, shape)
                      else Modifier.background(if (!released && !quiet) Theme.area else if (focus && released) TvTheme.focusWhite else Color.White.copy(alpha = 0f)))
                .then(if (progress == null || progress <= 0.0) Modifier else Modifier.drawWithContent {
                    val line = tvDp(3f).toPx()
                    val at = Offset(0f, size.height - line)
                    drawRect(de.paulherter.swiftly.design.SwiftlyTokens.Colors.buttonProgressTrack.color, at, Size(size.width, line))
                    drawRect(watchedTo, at, Size(size.width * progress.toFloat().coerceIn(0f, 1f), line))
                    drawContent()
                })
                .padding(horizontal = if (text == null) 0.dp else if (main) TvTheme.playInner else TvTheme.buttonInner),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(if (play) TvTheme.playGlyphGap else 8.dp, Alignment.CenterHorizontally)) {
            val symbolContent: @Composable () -> Unit = { symbol?.let { Symbol(it, if (play) TvTheme.playGlyph else if (text == null && tall == TvTheme.playHeight) TvTheme.roundGlyph
                else if (text == null && tall <= TvTheme.buttonHeightCompact) TvTheme.compactGlyph else 15.dp, color = color, strength = Strength.Semibold, description = if (text != null) text else null) } }
            val textContent: @Composable () -> Unit = { text?.let { Text(it, style = if (main) TvTheme.playLabel else TvTheme.button, color = color, maxLines = 1,
                modifier = if (wordsPending) Modifier.alpha(0f).clearAndSetSemantics {} else Modifier) } }
            // **Sort buttons show the arrow after the word** ("A-Z v" on tvOS), not a leading icon like every
            // other `TvButton`.
            if (symbolToText) { textContent(); symbolContent() } else { symbolContent(); textContent() }
        }
    }
}

/**
 * **Lets the remote leave a text field again**, for `TvField` and the PIN field (`TvPinEntry`).
 *
 * `BasicTextField` consumes all four arrows itself (caret moves) and reports them as handled, so the
 * D-pad could not leave the field, neither to "Next" nor to "Advanced" on the server page nor from
 * "Header name" to "Value". Whenever an arrow reaches the field (the system keyboard is not open and
 * takes it first) it moves focus instead. **OK brings the keyboard**: `onOpen` first (`TvField` lets
 * the system keyboard start only now), then `show()`, which also reopens it after Back closed it. Only
 * the remote's center key; Enter on a real keyboard still triggers the keyboard action.
 */
@Composable
fun Modifier.remoteBarField(onOpen: () -> Unit = {}): Modifier {
    val focus = androidx.compose.ui.platform.LocalFocusManager.current
    val keyboard = androidx.compose.ui.platform.LocalSoftwareKeyboardController.current
    return onPreviewKeyEvent { e ->
        val direction = when (e.key) {
            Key.DirectionUp -> androidx.compose.ui.focus.FocusDirection.Up
            Key.DirectionDown -> androidx.compose.ui.focus.FocusDirection.Down
            Key.DirectionLeft -> androidx.compose.ui.focus.FocusDirection.Left
            Key.DirectionRight -> androidx.compose.ui.focus.FocusDirection.Right
            else -> null
        }
        when {
            direction != null -> { if (e.type == KeyEventType.KeyDown) focus.moveFocus(direction); true }
            e.key == Key.DirectionCenter -> { if (e.type == KeyEventType.KeyUp) { onOpen(); keyboard?.show() }; true }
            else -> false
        }
    }
}

/**
 * Set by the keyboard's "Next" key just before focus moves on, so the field that takes focus in the next
 * moment opens the keyboard at once (typing goes on from field to field). Expires, so a "Next" that lands
 * on a button does not open the keyboard at the next unrelated field.
 */
internal object TvKeyboardHandoff {
    private var until = 0L
    fun arm() { until = android.os.SystemClock.uptimeMillis() + 500 }
    fun take(): Boolean = (android.os.SystemClock.uptimeMillis() <= until).also { until = 0L }
}

/**
 * Mirrors `Eingabefeld` in `Sources/tvOS/RootView.swift`. There an almost invisible `TextField`
 * sits behind the custom drawing, because tvOS forces a white capsule with glow and shadow on every
 * text field and it cannot be turned off. Compose needs no such detour: `BasicTextField` draws
 * nothing by itself and `decorationBox` takes over the whole surface, as in the search field in
 * `TvSearch`.
 *
 * **Focus does not open the system keyboard, OK does** (tvOS: select a field to type). Compose starts the
 * keyboard the moment a field takes focus, and the open keyboard window takes every D-pad key first (it moves
 * inside its own keys), so a remote could not leave the field except by closing the keyboard with Back first,
 * and every field it reached opened the keyboard again. The input session therefore waits until OK was
 * pressed (`typing`); until then the arrows move focus (`remoteBarField`). The keyboard's "Next" key keeps the
 * keyboard open on the next field (`TvKeyboardHandoff`), "Done"/"Go" closes it and runs `keyboardAction`.
 * A hardware keyboard types without the system keyboard.
 *
 * [next] replaces "the next element in the page" as the target of "Next", for pages with a button between
 * two fields.
 */
@OptIn(androidx.compose.ui.ExperimentalComposeUiApi::class)
@Composable
fun TvField(value: String, change: (String) -> Unit, placeholder: String, modifier: Modifier = Modifier,
          secret: Boolean = false, imeAction: ImeAction = ImeAction.Next,
          keyboardType: KeyboardType = KeyboardType.Text, keyboardAction: () -> Unit = {},
          /** Off while the page works on what was typed (`.disabled(...)` on tvOS). */
          enabled: Boolean = true, next: (() -> Unit)? = null,
          content: FieldContent = FieldContent.Plain,
          /** A glyph in front of the text (the globe of the address field) and the surface at rest. */
          icon: Glyph? = null, rest: Color = Theme.raised) {
    if (!secret) {
        TvFieldCore(value, change, placeholder, modifier, false, true, imeAction, keyboardType, keyboardAction, enabled, next, content, icon, rest)
        return
    }
    // A secret field gets the eye beside it, as on the phone: it only switches the mask; the label is the catalog's.
    var shown by remember { mutableStateOf(false) }
    Row(modifier, verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
        TvFieldCore(value, change, placeholder, Modifier.weight(1f), true, !shown, imeAction, keyboardType, keyboardAction, enabled, next, content, icon, rest)
        TvButton(null, if (shown) Glyph.EyeSlash else Glyph.EyeOpen,
            description = translated(if (shown) "Passwort verbergen" else "Passwort zeigen")) { shown = !shown }
    }
}

@OptIn(androidx.compose.ui.ExperimentalComposeUiApi::class)
@Composable
private fun TvFieldCore(value: String, change: (String) -> Unit, placeholder: String, modifier: Modifier,
          secret: Boolean, masked: Boolean, imeAction: ImeAction,
          keyboardType: KeyboardType, keyboardAction: () -> Unit,
          enabled: Boolean, next: (() -> Unit)?,
          content: FieldContent, icon: Glyph? = null, rest: Color = Theme.raised) {
    var focus by remember { mutableStateOf(false) }
    var typing by remember { mutableStateOf(false) }
    val focusSteerer = androidx.compose.ui.platform.LocalFocusManager.current
    val keyboard = androidx.compose.ui.platform.LocalSoftwareKeyboardController.current
    // **The on-screen keyboard's key must always lead somewhere.** Custom `KeyboardActions` replace the
    // default behavior (close keyboard): a field without `keyboardAction` had a "Done" that did
    // nothing, so from the user name one could not reach the password. The default is therefore "Next"
    // into the next field; the final action dismisses the keyboard so the D-pad drives the page again.
    val complete = { typing = false; keyboard?.hide(); keyboardAction() }
    val goNext = {
        TvKeyboardHandoff.arm()
        next?.invoke() ?: focusSteerer.moveFocus(androidx.compose.ui.focus.FocusDirection.Next)
        Unit
    }
    // The session of this field starts only once the user asked for the keyboard (see above).
    val interceptor = remember {
        androidx.compose.ui.platform.PlatformTextInputInterceptor { request, session ->
            snapshotFlow { typing }.first { it }
            session.startInputMethod(request)
        }
    }
    if (secret) VisibilityProtection()
    val color = if (focus) Theme.reason else Theme.fontText
    androidx.compose.ui.platform.InterceptPlatformTextInput(interceptor) {
    BasicTextField(value, change, singleLine = true, enabled = enabled,
        textStyle = TvTheme.body.copy(color = color),
        cursorBrush = SolidColor(color),
        visualTransformation = if (secret && masked) PasswordVisualTransformation() else VisualTransformation.None,
        keyboardOptions = KeyboardOptions(imeAction = imeAction, keyboardType = keyboardType),
        keyboardActions = KeyboardActions(onDone = { complete() }, onGo = { complete() }, onSearch = { complete() }, onNext = { goNext() }),
        modifier = modifier.height(TvTheme.fieldHeight).autofillAs(content, change)
            .onFocusChanged { focus = it.isFocused; typing = it.isFocused && TvKeyboardHandoff.take() }
            .remoteBarField(onOpen = { typing = true }),
        decorationBox = { inner ->
            // **No border**: a field is a filled surface, not a drawn outline (tvOS `InputField`: `raised` at rest, white in focus).
            Box(Modifier.fillMaxSize().clip(smoothRoundedShape(TvTheme.cornerGrey))
                    .background(if (focus) TvTheme.focusWhite else rest)
                    .padding(horizontal = TvTheme.fieldInner), contentAlignment = Alignment.CenterStart) {
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(TvTheme.fieldGap)) {
                    icon?.let { Symbol(it, 17.dp, color = if (focus) Theme.reason.copy(alpha = 0.55f) else Theme.fontVeryQuiet, strength = Strength.Medium) }
                    Box(Modifier.weight(1f)) {
                        if (value.isEmpty()) Text(placeholder, style = TvTheme.body,
                                                color = if (focus) Theme.reason.copy(alpha = 0.45f) else Theme.fontVeryQuiet)
                        inner()
                    }
                }
            }
        })
    }
}

/**
 * Mirrors `.tvChip(selected:)` (`SwiftlyChipStyle` on the TV device): the selected chip is a step up the surface ladder,
 * focus the white surface with dark text. **One weight**: 13 SemiBold in every state, 12 dp inside, 6 dp between symbol and word.
 */
@Composable
fun TvChip(text: String, an: Boolean, modifier: Modifier = Modifier,
           /** A symbol before the word (the guide's day chip: the calendar). */ leading: Glyph? = null,
           /** A symbol after the word (the day chip's chevron: it opens a box). */ trailing: Glyph? = null,
           perform: () -> Unit) {
    FocusArea(modifier, magnifier = TvTheme.focusPillMagnifier, press = true, perform = perform) { focus ->
        // The same glass as every filter of the app; the chosen one is lighter (never the accent), focus is the white surface with
        // dark text. Over a film the chips of the channel list keep their plain surfaces.
        val film = LocalSwiftlyOverVideo.current
        val ink = if (focus) Theme.reason else if (film) Theme.font else de.paulherter.swiftly.design.SwiftlyTokens.Colors.textOnGlass.color
        Row(Modifier.heightIn(min = TvTheme.chipHeight).clip(CircleShape)
                .then(when {
                    focus -> Modifier.background(TvTheme.focusWhite)
                    film -> Modifier.background(if (an) de.paulherter.swiftly.design.SwiftlyTokens.Colors.surfacePressed.color
                                                else de.paulherter.swiftly.design.SwiftlyTokens.Colors.surfaceTranslucent.color)
                    else -> Modifier.tvGlass(de.paulherter.swiftly.design.parts.SwiftlyGlass.Level.Chip, CircleShape)
                        .background(Color.White.copy(alpha = if (an) Look.chipChosen else 0f))
                })
                .padding(horizontal = TvTheme.chipInner),
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(TvTheme.chipGap)) {
            leading?.let { Symbol(it, 13.dp, color = ink, strength = Strength.Semibold) }
            Text(text, style = TvTheme.chipLabel, color = ink, maxLines = 1)
            trailing?.let { Symbol(it, 9.dp, color = ink, strength = Strength.Semibold) }
        }
    }
}

/**
 * Mirrors `SwiftlyCapsuleTV`: a capsule that expands something (library, filter, sort). Shape, height, padding and label
 * as `TvChip`, on the chip glass at rest and white in focus, no shadow.
 *
 * **With `symbol`, an icon in front instead of the trailing arrow, like the `ValuePill` on iPhone.** Icon, word and arrow
 * share one ink and one weight.
 */
@Composable
fun TvCapsule(text: String, modifier: Modifier = Modifier,
             /** `CapsuleStyle(symbol:)`; `null` means the trailing arrow. */
             symbol: Glyph? = null,
             /** `CapsuleStyle(arrow:)`: down when it expands something, right when it leads on. */
             arrow: Glyph = Glyph.AngleDown,
             /** `CapsuleStyle(active:)`: painted like focus while its panel is open (the opening pill stays white). */
             active: Boolean = false, perform: () -> Unit) {
    FocusArea(modifier, magnifier = TvTheme.focusPillMagnifier, press = true, perform = perform) { focus0 ->
        val focus = focus0 || active
        val ink = if (focus) Theme.reason else de.paulherter.swiftly.design.SwiftlyTokens.Colors.textOnGlass.color
        Row(Modifier.height(TvTheme.chipHeight).clip(CircleShape)
                // tvOS `SwiftlyCapsuleTV`: the iPhone's chip glass at rest, white only on focus.
                .then(if (focus) Modifier.background(TvTheme.focusWhite) else Modifier.tvGlass(de.paulherter.swiftly.design.parts.SwiftlyGlass.Level.Chip, CircleShape))
                .padding(horizontal = TvTheme.chipInner),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(TvTheme.chipGap)) {
            symbol?.let { Symbol(it, 11.dp, color = ink, strength = Strength.Semibold) }
            Text(text, style = TvTheme.chipLabel, color = ink, maxLines = 1)
            if (symbol == null) Symbol(arrow, 11.dp, color = ink, strength = Strength.Semibold)
        }
    }
}

/**
 * **The season title is the season button** (tvOS `AppParts.seasonTitle`): "Staffel 1 ⌄" in labelButton 15/600, white at rest
 * like the iPad's open tab, a white plate with dark ink on focus (rounded like Play beside it, as tall as every grey button). The quiet
 * button's padding hangs out to the left, so the word starts on the rail headings' line; the plate also reaches past the title's
 * slot above and below, so the words stand where they were measured. [canFocus] false keeps it out of the focus path.
 */
@Composable
fun TvSeasonTitle(text: String, modifier: Modifier = Modifier, active: Boolean = false, canFocus: Boolean = true, perform: () -> Unit) {
    FocusArea(modifier.height(TvTheme.chipHeight).wrapContentHeight(unbounded = true)
                  .offset(x = -TvTheme.seasonTitleInner).focusProperties { this.canFocus = canFocus }
                  .semantics { contentDescription = translated("Staffel wählen, %s", text) },
              magnifier = TvTheme.focusPillMagnifier, lift = true, liftCorner = TvTheme.cornerGrey, press = true, perform = perform) { focus0 ->
        val focus = focus0 || active
        val ink = if (focus) Theme.reason else Theme.fontText
        Row(Modifier.height(TvTheme.buttonHeight).clip(smoothRoundedShape(TvTheme.cornerGrey))
                .background(if (focus) TvTheme.focusWhite else Color.White.copy(alpha = 0f)).padding(horizontal = TvTheme.seasonTitleInner),
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(5.dp)) {
            Text(text, style = TvTheme.button.copy(fontSize = 15.sp, fontWeight = FontWeight.SemiBold, letterSpacing = 0.sp), color = ink, maxLines = 1)
            Symbol(Glyph.AngleDown, 11.dp, color = ink, strength = Strength.Semibold)
        }
    }
}

/** Mirrors `.tvRow()`: selection lists and action panel: no magnification, a white surface with dark type. */
@Composable
fun TvRow(text: String, symbol: Glyph? = null, right: String? = null, checkmark: Boolean = false,
            modifier: Modifier = Modifier,
            /** The selected row of a selection panel carries its icon in the accent (`Handlungstafel.selected`). */
            symbolColor: Color = Theme.font,
            /** The words at rest (a ticked season reads in the accent). */
            textColor: Color = Theme.fontText,
            /** A long text may wrap (up to 3 lines) and the row grows with it, instead of being cut off. */
            wraps: Boolean = false, perform: () -> Unit) {
    FocusArea(modifier.fillMaxWidth(), magnifier = 1f, perform = perform) { focus ->
        Row(Modifier.fillMaxWidth().then(if (wraps) Modifier.heightIn(min = TvTheme.rowsHeight) else Modifier.height(TvTheme.rowsHeight)).clip(smoothRoundedShape(TvTheme.cornerRow))
                .background(tvRowSurface(focus)).padding(horizontal = TvTheme.rowInner),
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            symbol?.let { Symbol(it, 15.dp, color = tvRowInk(focus, symbolColor), strength = Strength.Medium) }
            Text(text, style = TvTheme.body.copy(fontWeight = FontWeight.Medium),
                 color = tvRowInk(focus, textColor), maxLines = if (wraps) 3 else 1, overflow = TextOverflow.Ellipsis,
                 modifier = Modifier.weight(1f).then(if (wraps) Modifier.padding(vertical = 8.dp) else Modifier))
            right?.let { Text(it, style = TvTheme.tile, color = tvRowQuiet(focus), maxLines = 1) }
            if (checkmark) Symbol(Glyph.Checkmark, 13.dp, color = tvRowInk(focus, Theme.accent), strength = Strength.Semibold)
        }
    }
}

/**
 * Mirrors the rows of `ActionPanel` (`TVMenuRowStyle`): 76 pt high, 26 pt padding, 30/500 in every state, pure white on the menu's
 * glass; focus a white surface with dark text, no magnification. A cautionary row keeps its warning colour in focus.
 *
 * `check` set: a selection menu (sort, filter, library): a 30 pt check in a 32 pt slot, empty on the other rows.
 * `check` null: an action list with its own symbol in a 38 pt column.
 */
@Composable
fun TvMenuRow(text: String, modifier: Modifier = Modifier, symbol: Glyph? = null, check: Boolean? = null,
              cautionary: Boolean = false, right: String? = null,
              wraps: Boolean = false,
              /** There, but nothing to press right now. */
              quiet: Boolean = false, perform: () -> Unit) {
    FocusArea(modifier.fillMaxWidth(), magnifier = 1f, perform = perform) { focus ->
        val ink = when {
            quiet -> if (focus) tvRowQuiet(true) else Theme.fontQuiet
            cautionary -> Theme.warning
            focus -> Theme.reason
            else -> de.paulherter.swiftly.design.SwiftlyTokens.Colors.textOnGlass.color
        }
        Row(Modifier.fillMaxWidth().then(if (wraps) Modifier.heightIn(min = TvTheme.menuRowHeight) else Modifier.height(TvTheme.menuRowHeight))
                .clip(smoothRoundedShape(TvTheme.cornerMenuRow))
                .background(tvRowSurface(focus)).padding(horizontal = TvTheme.rowInner),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(if (check != null) 10.dp else 11.dp)) {
            if (check != null) {
                Box(Modifier.width(16.dp), contentAlignment = Alignment.Center) {
                    if (check) Symbol(Glyph.Checkmark, 15.dp, color = ink, strength = Strength.Semibold)
                }
            } else symbol?.let {
                Box(Modifier.width(19.dp), contentAlignment = Alignment.Center) { Symbol(it, 15.dp, color = ink, strength = Strength.Medium) }
            }
            Text(text, style = TvTheme.body.copy(fontWeight = FontWeight.Medium),
                 color = ink, maxLines = if (wraps) 3 else 1, overflow = TextOverflow.Ellipsis,
                 modifier = Modifier.weight(1f).then(if (wraps) Modifier.padding(vertical = 8.dp) else Modifier))
            right?.let { Text(it, style = TvTheme.tile, color = ink, maxLines = 1) }
        }
    }
}

/**
 * Mirrors `TileContent`: image, below it title and subtitle, **always there**, never over the
 * image and never only on focus. Focus is the growth (`focusMagnifierTile`), and the edge of light (`tvFocusLight`).
 */
@Composable
fun TvTile(image: String?, title: String, subline: String?, landscape: Boolean = false, progress: Double? = null,
             mark: String? = null, markCount: Int = 0,
             modifier: Modifier = Modifier, opacity: Float = 1f, titleQuiet: Boolean = false,
             /** Watched: the image is only darker, not translucent (`WATCHED_DIM`, like `Gesehenhaken`). */
             dimmed: Boolean = false,
             /** The server knows this title but has no file: said by TalkBack as well. */
             missingNote: String? = null,
             /** Menu key or long OK: the tile menu. */
             lengthy: (() -> Unit)? = null,
             focusChanged: (Boolean) -> Unit = {},
             /**
              * **A replacement for the image** (`TileContent.substitute`), only on a collection without its
              * own poster (`Sammlungsmosaik`). `null` everywhere else, and the image is shown as usual.
              */
             substitute: (@Composable () -> Unit)? = null,
             /** A mark at the picture's top left (`SwiftlyTile(leadingCorner:)`): part of the picture, so it grows and moves with focus. */
             leadingCorner: (@Composable BoxScope.() -> Unit)? = null,
             /** A mark at the picture's top right that is not a tile mark: a Seerr state (`SwiftlyTile(card:)` on tvOS). */
             trailingCorner: (@Composable BoxScope.() -> Unit)? = null, perform: () -> Unit) {
    val width = if (landscape) TvTheme.landscapeWidth else TvTheme.posterWidth
    // **The tile speaks as a whole**: title plus progress or badge, not just the title from the image
    // (the info below the image is visible, but TalkBack would not reach it otherwise).
    val share = progress?.takeIf { it > 0.0 && it < 1.0 }
    val marksWording = when (mark) {
        "offen" -> translated("%lld offen", markCount)
        "staffeln" -> if (markCount == 1) translated("1 Staffel") else translated("%lld Staffeln", markCount)
        "gesehen" -> translated("Gesehen")
        else -> null
    }
    val description = listOfNotNull(
        title, subline,
        share?.let { translated("%lld Prozent gesehen", (it * 100).toInt()) } ?: marksWording,
        missingNote
    ).joinToString(", ")
    // The caption reads the tile's focus (`TileContent`): the focused title is white and semibold and drops 14 pt.
    var tileFocus by remember { mutableStateOf(false) }
    val drop by animateFloatAsState(if (tileFocus) TvTheme.captionDrop.value else 0f,
        if (motionReduced()) Motion.fadeReduced() else tween(TvTheme.focusDuration, easing = TvTheme.focusCurve), label = "titelsenkung")
    Column(modifier.width(width)) {
        FocusArea(modifier = Modifier.semantics(mergeDescendants = true) { contentDescription = description },
                  magnifier = TvTheme.focusMagnifierTile,
                  focusChanged = { tileFocus = it; focusChanged(it) }, lengthy = lengthy, perform = perform) { focus ->
            // The episodes over a film keep their corners.
            val film = LocalSwiftlyOverVideo.current
            val shape = smoothRoundedShape(if (film) (if (landscape) TvTheme.cornerTileWide else TvTheme.cornerTile) else if (landscape) TvTheme.cornerWide else TvTheme.cornerPoster)
            Box(Modifier.size(width, if (landscape) TvTheme.landscapeHeight else TvTheme.posterHeight)
                    .clip(shape).background(Theme.area).tvFocusLight(focus, shape)) {
                // No placeholder drawing of its own: if the image is missing or still loading, `Theme.area`
                // stays visible, as `Picture` does in `Sources/tvOS/Style.swift` (also just a surface, no icon).
                if (substitute != null) Box(Modifier.fillMaxSize().alpha(opacity)) { substitute() }
                // Decorative: the tile already announces its description above, as a whole.
                else ServerPicture(model = image, contentDescription = null, contentScale = ContentScale.Crop,
                                colorFilter = if (dimmed) de.paulherter.swiftly.WATCHED_DIM else null,
                                modifier = Modifier.fillMaxSize().alpha(opacity))
                // Mirrors `ProgressBar` in `Sources/tvOS/Style.swift`: **flush with the bottom edge, full
                // width, square**; the rounding comes only from the tile's clipping.
                progress?.takeIf { it > 0 && de.paulherter.swiftly.LocalProgressShow.current }?.let { a ->
                    // tvOS `SwiftlyTile`: a soft shade over the lowest 88 pt so the bar reads on a bright picture, then 6 pt on `progress-track`.
                    Box(Modifier.align(Alignment.BottomStart).fillMaxWidth().height(tvDp(88f)).background(Brush.verticalGradient(
                        listOf(Color.Transparent, de.paulherter.swiftly.design.SwiftlyTokens.Colors.scrimTileProgress.color))))
                    Box(Modifier.align(Alignment.BottomStart).fillMaxWidth().height(tvDp(6f))
                            .background(de.paulherter.swiftly.design.SwiftlyTokens.Colors.progressTrack.color)) {
                        Box(Modifier.fillMaxWidth(a.toFloat().coerceIn(0f, 1f)).fillMaxHeight().background(Theme.accent))
                    }
                }
                // Mirrors `Kachelplakette` in `Sources/tvOS/TVComponents.swift`: check mark, "N open" or "N seasons".
                // Also shown over a missing poster, as on tvOS.
                mark?.let { TvTileBadge(it, markCount, Modifier.align(Alignment.TopEnd)) }
                leadingCorner?.let { Box(Modifier.align(Alignment.TopStart)) { it() } }
                // The mark carries the tile's corner inset itself (`TvCoverBadge`), the same for the tile's own marks and a Seerr state.
                trailingCorner?.let { Box(Modifier.align(Alignment.TopEnd)) { it() } }
            }
        }
        // **Only the focused tile's title is white and semibold**; the others step back to fontQuiet (watched titles
        // too, `titleQuiet`). Design: caption mt 18, 26/500, one 34 high line, drops 14 when focused (pt / 2 here).
        // Like Apple TV: the title stays Regular in every state (a heavier weight shifts the width), gap 2 (4 pt / 2),
        // fixed line heights so every tile ends at the same height and no second line is cut off.
        Column(Modifier.padding(top = TvTheme.captionTop).graphicsLayer { translationY = drop.dp.toPx() },
               verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Text(title, style = TvTheme.tileCaptionFixed,
                 color = if (tileFocus) Theme.fontText else Theme.fontQuiet,
                 maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.height(TvTheme.captionLine))
            subline?.let { Text(it, style = TvTheme.tileSublineFixed, color = TvTheme.tileSublineColor, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.height(TvTheme.captionLine)) }
        }
    }
}

/**
 * The tile's own mark (`gesehen`, `offen`, `staffeln`): drawn by the shared cover badge (`TvCoverBadge.kt`), the same plate as the
 * Seerr state, not a plate of its own.
 */
@Composable
fun TvTileBadge(mark: String, figure: Int, modifier: Modifier = Modifier) {
    tvCoverMark(mark, figure)?.let { TvCoverBadge(it, modifier) }
}

/**
 * **"Läuft" on the running episode's picture** (tvOS `RunningMark`, the iPad's mark at the TV's factor, here in dp = iPad pt):
 * play glyph 9 and "Läuft" 11/700 in #111111 on the accent capsule, 20 high, padding 8, gap 4, 10 from the corner. A soft shadow
 * (black 55 %, radius 8, y 2) lifts it off a bright still.
 */
@Composable
fun TvRunningMark() {
    val type = de.paulherter.swiftly.design.SwiftlyPending.playerTileNow
    val ink = de.paulherter.swiftly.design.SwiftlyPending.playerTileNowInk.color
    Row(Modifier.padding(10.dp).height(20.dp)
            .shadow(8.dp, CircleShape, ambientColor = Color.Black.copy(alpha = 0.55f), spotColor = Color.Black.copy(alpha = 0.55f))
            .background(Theme.accent, CircleShape).padding(horizontal = 8.dp)
            .clearAndSetSemantics {},
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(4.dp)) {
        Symbol(Glyph.Play, 9.dp, color = ink, strength = Strength.Bold)
        Text(translated("Läuft"), color = ink, maxLines = 1,
             style = TvTheme.small.copy(fontSize = type.size.sp, fontWeight = FontWeight.Bold, lineHeight = type.lineHeight.sp, letterSpacing = 0.sp))
    }
}

/** Row title: above the strip, inset like the tiles. */
@Composable
fun TvRailsTitle(text: String, modifier: Modifier = Modifier) {
    Text(text, style = TvTheme.rail, color = Theme.fontText, maxLines = 1,
         modifier = modifier.padding(start = TvTheme.edgePage, bottom = TvTheme.titleSpacing - TvTheme.railsPadding))
}

/**
 * Mirrors `Hinweisstreifen` in `Sources/tvOS/Style.swift`: warning band with triangle and text,
 * disappears after six seconds. Sizes halved against tvOS, like everywhere in `TvTheme`. Wired as on
 * the phone (`TitlePage.Hinweisstreifen`): its own `meldung` state per page, no shared place like
 * `AppModel.errorMessage` on tvOS, since Android has no such source.
 */
@Composable
fun TvHintStrip(text: String, modifier: Modifier = Modifier, close: () -> Unit) {
    // In and out over 200 ms (tvOS `MainView`, motion role `select`); the page drops the text only once the strip is gone.
    val shown = remember { androidx.compose.animation.core.Animatable(0f) }
    val fade = tvTween<Float>(TV_SELECT_MS)
    LaunchedEffect(text) {
        shown.animateTo(1f, fade)
        kotlinx.coroutines.delay(6000)
        shown.animateTo(0f, fade)
        close()
    }
    Row(modifier.graphicsLayer { alpha = shown.value }.widthIn(max = 550.dp)
            .clip(smoothRoundedShape(TvTheme.cornerGrey))
            .background(Theme.raised)
            .border(1.dp, Theme.warning.copy(alpha = 0.3f), smoothRoundedShape(TvTheme.cornerGrey))
            .padding(horizontal = 15.dp, vertical = 10.dp),
        horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
        Symbol(Glyph.Warning, 13.dp, color = Theme.warning)
        Text(text, style = TvTheme.tile, color = Theme.warning, maxLines = 2, overflow = TextOverflow.Ellipsis)
    }
}

/**
 * Mirrors `SettingsRowsStyle` (settings look) on tvOS: a row of the design, 84 pt (42 dp) at least, 30/500 white,
 * no surface at rest. In focus a white surface reaches 13 dp (26 pt) over the row on both sides, its corner the group's less the
 * room around the rows (`SwiftlyTvLook.row`), dark type, with the lift shadow.
 */
@Composable
fun TvSettingsRow(modifier: Modifier = Modifier, enabled: Boolean = true, focusChanged: (Boolean) -> Unit = {},
                  spacing: Dp = 0.dp, perform: () -> Unit, content: @Composable RowScope.(focus: Boolean) -> Unit) {
    FocusArea(modifier.fillMaxWidth().focusProperties { canFocus = enabled }, magnifier = TvTheme.focusPillMagnifier, lift = true,
              liftCorner = TvTheme.cornerRow, focusChanged = focusChanged, perform = { if (enabled) perform() }) { focus ->
        Box(Modifier.fillMaxWidth().heightIn(min = TvTheme.rowsHeight)) {
            if (focus) Box(Modifier.matchParentSize()
                .layout { m, c -> val p = m.measure(c.copy(minWidth = c.maxWidth + 26.dp.roundToPx(), maxWidth = c.maxWidth + 26.dp.roundToPx())); layout(c.maxWidth, p.height) { p.place(-13.dp.roundToPx(), 0) } }
                .clip(smoothRoundedShape(TvTheme.cornerRow)).background(TvTheme.focusWhite))
            // tvOS `rowPadV`, 14 pt: only a row with two lines or a picture grows past its least height.
            Row(Modifier.fillMaxWidth().heightIn(min = TvTheme.rowsHeight).padding(vertical = tvDp(14f)).alpha(if (enabled) 1f else 0.4f),
                verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(spacing), content = { content(focus) })
        }
    }
}
