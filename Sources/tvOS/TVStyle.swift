import Foundation
import JellyfinKit
import SwiftUI
import SwiftlyCore
import SwiftlyDesign

/// Dimensions, type sizes and building blocks for the TV.
///
/// The colors live in `Sources/Shared/Colors.swift` and match the iPhone.
/// Everything else is TV-specific: 1920 × 1080 instead of 390 × 844, three meters
/// of distance instead of arm's length, a remote instead of a finger.
///
/// **The one rule that carries everything: focus is white, selection is accent.**
/// The white focus fill is the same button that is called `PrimaryButtonStyle` on
/// iOS: white surface, black text. On tvOS it means "the remote is here". The
/// accent ring around a focused tile does not break the iOS rule, it applies it:
/// accent carries progress, **selection** and the Direct Play proof.
///
/// No Apple standard controls, as on iOS: no `TabView`, no `List`, no
/// `.buttonStyle(.card)`. Apple's card adds shadow, parallax and a flash that
/// don't fit a flat design, and Android TV cannot draw it. The tile gets its own version of
/// the same idea instead (growth `focusMagnifierTile`, edge of light, one sheen sweep): drawn
/// by `SwiftlyTile` in `Packages/SwiftlyDesign`, values from `tv-spec.json`, same on both TVs.
extension Theme {
    /// **Same names as on the iPhone**, so the shared building blocks in
    /// `Sources/Shared` find them here. The values are this platform's; the role is
    /// the same.
    static var motionReduced: Bool {
        UIAccessibility.isReduceMotionEnabled
    }
    /// Short cross-fade used when Reduce Motion is on. Same value as on the iPhone,
    /// for the shared transitions (`AccountSwitchTransition`).
    static let fadeReduced: Animation = SwiftlyMotion.reduced
    static let listTitle = Font.app(size: 30, weight: .semibold)

    // The corner ladder is further down under "MARK: Ecken", all four levels in one
    // place with the math.

    // MARK: - Press feedback

    /// **Press: in immediately, out over 0.12 s**, as on iPhone and Mac. Symmetric
    /// was wrong: feedback on a press must have no duration, the release may.
    static func pressCurve(_ pressed: Bool) -> Animation? {
        pressed ? nil : SwiftlyMotion.quick
    }

    /// **Same two styles as on the iPhone**, so the shared building blocks in
    /// `Sources/Shared` find them here. A row gets a surface, a button gets smaller:
    /// every button answers the press.
    struct PressRow: ButtonStyle {  // lint-components: allow tv focus style, package tv mode pending
        func makeBody(configuration: Configuration) -> some View {
            configuration.label
                .background(Theme.font.opacity(configuration.isPressed ? 0.06 : 0))
                .animation(Theme.pressCurve(configuration.isPressed), value: configuration.isPressed)
        }
    }

    /// The package's press style, as on the other platforms: the shared pages call it with their own arguments.
    typealias PressButton = SwiftlyPressStyle


    // MARK: Dimensions — Apple TV

    /// The safe area on 1920 × 1080. Apple's guideline, and it holds: TVs crop at the
    /// edge, some more, some less.
    ///
    /// **Measured from the screen edge, not from the system margin.** tvOS already
    /// keeps 80 free on the sides; putting `edgePage` on top gives 160, twice as far
    /// in as the design. `MainView` therefore removes the system margin once for all
    /// sections.
    ///
    /// Less than 80 would be a risk, not polish: below that TVs crop, and the
    /// simulator never shows it.
    static let edgePage: CGFloat = TVSpec.edgePage
    static let edgeTop: CGFloat = TVSpec.edgeTop

    // MARK: Header bar

    /// Top edge of the bar, measured from the screen edge: the safe area.
    ///
    /// Apple's guideline gives the **system bar** a fixed 46 pt from the top. Copied,
    /// it looked off, for a reason the number doesn't show: Apple's bar is
    /// horizontally **centered** and narrow, ours is left-aligned and starts at 80.
    /// 46 on top against 80 on the sides reads as a mistake.
    ///
    /// So the safe area: 60 on top, 80 on the sides. That is the ratio the margin is
    /// meant for on tvOS anyway, with more at the sides because of overscan.
    static let barTop: CGFloat = edgeTop
    static let stripHeight: CGFloat = TVSpec.stripHeight
    /// The glyph before a tab's word and the watchlist symbol at the right: the size of the tab word (30).
    static let tabGlyph: CGFloat = 30
    /// Bottom edge. The header gradient hangs on it, so it follows if the bar ever
    /// moves.
    static var barBottom: CGFloat { barTop + stripHeight }

    // MARK: Corners

    /// **The corner ladder: the same roundness as on the iPhone, not the same
    /// number.**
    ///
    /// **The measure is the ratio of radius to the size of the thing it rounds.**
    /// Only that decides how round a corner *looks*: 10 on a 112 wide poster is
    /// 0.089, 16 on a 208 wide one only 0.077, so the TV poster was flatter than the
    /// phone's despite the bigger number. And since things don't all grow equally on
    /// the TV (poster 112 → 208 is 1.86, button 48 → 76 only 1.58), a fixed factor
    /// for corners cannot exist.
    ///
    /// Per level: take the iPhone ratio, multiply by the TV size of the **same
    /// thing**, round to an even number.
    ///
    ///     Level          iPhone: thing / corner   Ratio   TV: thing            Calculation     new
    ///     cornerSmall      badge 24 high /  8       0.333   badge 47 high        47 × 0.333 = 15.7
    ///                    Plakette 24 high / 8     0.333   Plakette.fern 41     41 × 0.333 = 13.7   14
    ///     ecke           button 48 high / 10      0.208   button 76 high       76 × 0.208 = 15.8   16
    ///     cornerTile     poster 112 wide / 10     0.089   poster 208 wide      208 × 0.089 = 18.6  18
    ///     eckeFlaeche    board, row 58 / 16       0.276   board, row 84        84 × 0.276 = 23.2   24
    ///
    /// The ladder is therefore **14 / 16 / 18 / 24**. Two points of difference are
    /// the right step on a TV: 1920 pt at three meters covers about the same visual
    /// angle as 390 pt at arm's length, so a TV point is roughly a fifth of an iPhone
    /// point.
    ///
    /// Only `cornerSmall` stands out: it **drops** from 16 to 14 while everything else
    /// grows. Same math: small badges grow less from phone to TV than the rest (24 →
    /// 41…47).
    static let corner: CGFloat = CGFloat(SwiftlyDesignTokens.Tv.radiusControl)   // token radius.control
    /// Posters and tiles. On the iPhone the same number as the button (both 10); here
    /// two more than the button because the poster grew more than it did. Two points
    /// are no rank at three meters, just honest rounding: to merge them, use 18 for
    /// both.
    static let cornerTile: CGFloat = CGFloat(SwiftlyDesignTokens.Tv.radiusTile)   // token radius.tile (24; was 18)
    /// **The small corner, for badges and pills.** Used by the `ProofRow` badge,
    /// `Badge.far` and the badge on top of a tile, all between 36 and 47 pt high.
    static let cornerSmall: CGFloat = CGFloat(SwiftlyDesignTokens.Tv.radiusSmall)   // token radius.small
    /// **A surface or board of its own:** the `Handlungstafel` and the season sheet
    /// of the Seerr page, both 620 pt wide with rows of `rowsHeight`.
    ///
    /// Measured by **row height**, not width: the board is 620 wide on the TV against
    /// 342 on the iPhone, but content width is 1760 against 354. By width the corner
    /// would come out at 80, clearly no longer a board. The row is the thing the
    /// roundness is read from.
    static let cornerArea: CGFloat = CGFloat(SwiftlyDesignTokens.Tv.radiusArea)   // token radius.area (26; was 24)

    /// **Not a ladder level, but a placeholder bar.** A `Ladefeld` standing for a
    /// line of text is 16 to 30 pt high; the same 0.23 as for the small field gives 4
    /// to 7 there. One number for all three, because a point of difference on a bar
    /// that only says "text goes here" tells nothing.
    static let cornerBar: CGFloat = TVSpec.cornerBar

    /// Posters stay 2:3 as on the iPhone, just larger.
    static let posterWidth: CGFloat = 208
    static let posterHeight: CGFloat = 312

    /// 16:9 landscape, for "Continue Watching", where a still says more than the
    /// cover.
    static let landscapeWidth: CGFloat = 448
    /// Image width. tvOS always works in 1920 × 1080 points.
    static let screenWidth: CGFloat = 1920
    static let landscapeHeight: CGFloat = 252

    /// All spacing is chosen so the **focused** tile has room, not the resting one.
    /// At ×1.08 a poster grows by 25 pt, a good 12 per side; a landscape tile by 20.
    /// Sizing the spacing on the resting state makes it too tight at first focus.
    /// 52 since 11.12. (pruefer round 1, C4 „mehr Luft“): at ×1.1 the focused tile came within ~10 pt of its neighbour.
    static let tileSpacing: CGFloat = 52
    /// Height of the fixed info zone, measured from the screen edge.
    ///
    /// **It sets the row window: 1080 − 510 = 570.** That window must hold a whole
    /// row section, or tvOS cannot free title and tiles together and the title slides
    /// out:
    ///
    ///     Poster row    = 24 + 45 + 16 + (20 + 390 + 20) + 28 = 543
    ///     Landscape row = 24 + 45 + 16 + (20 + 331 + 20) + 28 = 484
    ///
    /// 510 rather than 560: with 560 only 520 remain, and the poster row would not
    /// fit.
    static let heroHeight: CGFloat = 510

    /// **How much lower a detail page sits than the start page.**
    ///
    /// The start page puts its text block at 196, the detail page's design at 140,
    /// because the header bar sits above the start page and nothing above the detail
    /// page. On screen it is the same info for the same film, and on press it jumped
    /// up by these 56.
    ///
    /// The bar is not drawn, but its space is kept. **The background does not move**:
    /// the backdrop is in the same stack and keeps its position.
    ///
    /// The whole block moves, not the spacing inside it. The header zone therefore
    /// grows by the same amount, and the board dimensions still hold:
    ///
    ///     196 + 68 + 8 + 40 + 22 + 80 + 36 + 76 = 526   block ends at 566
    ///     + 24 = 590   row title: 590 − 526 = 64, as in the board
    static let headerOffsetDetail: CGFloat = 56

    /// Line height and line spacing of the description.
    ///
    /// **Calculated, not estimated.** The board gives a line height of 40; measured
    /// at 29 pt type it is about 35 plus the 11 `lineSpacing`, so 46 per line from
    /// the second. With the 120 from the board math only two lines fit although
    /// `lineLimit` was three: the third was silently cut off.
    ///
    /// **37, now that body text is 30.** The 35 applied to 29 pt; the same math (line
    /// height about 1.21 × size) gives about 36.2 at 30. Rounded up to 37 so the
    /// third line is not cut off at the decimal again.
    static let descriptionRow: CGFloat = 37
    static let descriptionPadding: CGFloat = 7

    /// How high `rows` lines of description stand: 3 → 133, 2 → 85.
    /// Design body: 30 pt at line-height 1.45 = 43.5 per line.
    static func descriptionHeight(_ rows: Int) -> CGFloat {
        CGFloat(rows) * 43.5
    }

    /// The episode title above the info row: 44 high, 10 spacing.
    static let secondRowHeight: CGFloat = 44

    /// **Fixed height of the head block: title, info row, description.**
    ///
    /// Title 68 + `detailsPadding` 8 + `markHeight` 40 + 22 + description 127 = 265.
    /// Fixed so nothing below depends on content: a film without description, a long
    /// title, an episode with a subtitle. The block is always the same height, so the
    /// button row always sits in the same place.
    ///
    /// **The top edge of every main page** (Home, Movies, Shows, Watchlist, Search),
    /// measured from the screen edge. On Home the title starts here, on Movies, Shows
    /// and Watchlist the chip row, in Search the field.
    ///
    /// Aligning the **bottom** edges instead made each page derive its spacing back
    /// from the height of its first element, which lines pages up on an invisible
    /// line; what is visible is where something starts. The 48-high chips began at
    /// 216, 20 lower than the Home title, and the page felt top-heavy. Now everything
    /// starts on one line: 196.
    static let contentTop: CGFloat = 196

    /// Where the grid below the chip row begins, measured from the safe edge where
    /// the scroll area starts. The loading placeholder sits exactly where the first
    /// posters will stand.
    static var gridTop: CGFloat { contentTop - edgeTop + chipHeight + capsuleRailPadding }
    /// Between the chip row and the grid below.
    static let capsuleRailPadding: CGFloat = 48

    // MARK: Info row

    /// **One height for all badges of the info row**: rating, age rating, Direct
    /// Play.
    ///
    /// There used to be two shapes: the badge (symbol 22, word 26, 8 vertical, about
    /// 47 high) and the age-rating pill (24 in 14/6, about 41). Side by side the age
    /// rating looked like a different element, though it is the same kind of info.
    /// And 47 was too heavy: the play button is 76 high, so the badge was over half
    /// as loud as the one thing to press here. Order: title > play button > info.
    ///
    /// Now one height, set rather than derived from type and padding, so a symbol
    /// next to the word cannot shift it. 40 is double the iPhone badge (13 medium in
    /// 4 vertical, about 24), rounded down to the step that suits the info type.
    static let markHeight: CGFloat = 44
    /// Type in the badge: the info level (24), medium, so year, runtime and the words
    /// in the badges share **one** size on one baseline.
    static let markFont = Font.app(size: 24, weight: .medium)
    /// The symbol before the word, one step below the type.
    static let markCharacter: CGFloat = 20
    /// Horizontal padding. Before a symbol, two less on the left: the symbol is
    /// narrower than its cell, otherwise the word sits visibly off-center.
    static let markInner: CGFloat = 16
    /// Between symbol and word.
    static let markCharacterSpacing: CGFloat = 8
    /// **One gap across the whole row**: between "2019 · 1 h 52 min" and the first
    /// badge just as between badges. A 24 gap between everything let the badges fall
    /// apart; 16 is double the iPhone's 8.
    static let detailsSpacing: CGFloat = 12
    /// Between title and info row. 8 instead of 14 because the row is 6 higher (40
    /// instead of 34): the block stays as high as before and the button row stays in
    /// place.
    static let detailsPadding: CGFloat = 20

    /// Design title line: 56 pt at line-height 1.1 = 62.
    static let titleSlot: CGFloat = 62
    /// Design detail block: left 80, top 180, width 1040; buttons 44 below the text.
    static let detailTop: CGFloat = 180
    static let detailWidth: CGFloat = 1040
    static let spacingAboveButtons: CGFloat = 44

    static var infoHeight: CGFloat { infoHeight(secondLine: false) }

    /// **One description line fewer with an episode title.**
    ///
    /// Three lines are right while the title stands alone. An episode title costs 54
    /// pt, and the third line ran into the row title below.
    ///
    ///     without: 68 + 8 + 40 + 22 + 127 = 265
    ///     with:    68 + 54 + 8 + 40 + 22 + 81 = 273
    ///
    /// The block grows by only eight instead of 54: the episode title takes its space
    /// mostly from the description, not from the page.
    static func infoHeight(secondLine: Bool) -> CGFloat {
        titleSlot + (secondLine ? secondRowHeight : 0) + detailsPadding + markHeight + 22
        + descriptionHeight(2)
    }

    /// Head zone of a detail page, **calculated, not set.**
    ///
    ///     196 (block begins)  + 258 (infoHeight) = 454
    ///     + 36 + 76 (button row)                     = 566
    ///     + 64 (spacing from the board) − 24 (railsHeaderPadding)
    ///     = 606
    ///
    /// Larger than the 510 of Home, and it has to be: the button row is added and the
    /// block sits 56 lower. Home does not need the room, its block ends at 454 and
    /// the rows still begin at 534.
    static var heroHeightDetail: CGFloat {
        detailTop + infoHeight
        + spacingAboveButtons + buttonHeight + spacingUnderButtonRail - railsHeaderPadding
    }

    /// The spacing below the button row: 64.
    ///
    /// Shortening it to 36 was based on the belief that the first row sticks 26 pt
    /// off the screen. **It does not.** Measured against a screenshot with the tile
    /// width as scale, the row ends with its caption at about 1005, leaving 75 pt.
    /// The shorter figure rested on two overestimated values (row title 46, caption
    /// 122). Focus behavior does not depend on this height.
    /// Movie page: hero 616 plus railsHeaderPadding 24 puts the rail heading at 640.
    static let spacingUnderButtonRail: CGFloat = 105

    /// Vertical room in the horizontal strip.
    ///
    /// The focused tile grows by 1.08 beyond its layout size, about 25 pt for a
    /// poster, a good 12 per side. Without this room the surface clips the tile at
    /// the top and its subline at the bottom. 30 since 11.12. (C4 „mehr Luft“): at ×1.1 the grown tile came within
    /// ~8 pt of the row title.
    static let railsPadding: CGFloat = 30

    /// Above the row title: the upper part of the row spacing.
    ///
    /// It belongs **inside the section**, not between sections. Only then does it
    /// count when tvOS frees the section on focus; between sections it would be
    /// filler again.
    static let railsHeaderPadding: CGFloat = 24

    /// From row to row. Three parts, all inside the section: space below the strip
    /// (28) + its focus room (20) + room above the next title (24).
    static let railsSpacing: CGFloat = 72

    /// Between row title and the tiles below. The strip's focus room counts; the head
    /// carries only the rest.
    static let titleSpacing: CGFloat = 28

    /// Below the last row, **in addition**.
    ///
    /// At the end stop the bottom edge of the content sits on the window edge. Below
    /// it is already the last section's spacing with focus room, 28 + 20 = 48. Only
    /// the rest up to the 60 that tvOS keeps free at the bottom comes here. More
    /// would be the "huge gap at the bottom"; derived rather than set, it cannot
    /// drift apart.
    static var completionPadding: CGFloat {
        edgeTop - (railsSpacing - railsPadding - railsHeaderPadding) - railsPadding
    }

    /// The library as a grid.
    static let gridColumns = 7
    /// **50, not 56, otherwise the grid does not fit the screen.**
    ///
    ///     7 × 208 + 6 × 56 + 2 × 80 = 1952   at 1920 width
    ///     7 × 208 + 6 × 50 + 2 × 80 = 1916
    ///
    /// With 56 `LazyVGrid` squeezes the posters to make the row fit. They then stand
    /// narrower than the same 208 on Home, and the row looks cramped for no visible
    /// reason. With 50 the posters stay what they are and the four points left over
    /// spread out.
    ///
    /// **Design "Neu": gap 40, posters fixed 208 × 312**, so the 7 columns are 1696 wide and
    /// the grid is left-aligned at 80 (the alphabet rail sits in the free right strip).
    static let gridColumn: CGFloat = 40
    /// Row 1 top 300, row 2 top 722: 722 − 300 − (312 + captionTop 18 + captionLine 34) = 58.
    static let latticeRow: CGFloat = 58

    /// Design caption: mt 18, one 34 high line; focused it drops 14.
    static let captionTop: CGFloat = 18
    static let captionLine: CGFloat = 34
    static let captionDrop: CGFloat = 14
    /// Design tab: 68 high, 28 padding.
    static let tabHeight: CGFloat = 68
    static let tabPadding: CGFloat = 28

    static let buttonHeight: CGFloat = 76
    /// Library rail pills (design: 56). Other controls that read this stay in step.
    static let chipHeight: CGFloat = SwiftlyChipTheme.tvHeight
    static let rowsHeight: CGFloat = TVSpec.rowsHeight

    // MARK: Focus

    /// **The focus ladder: three levels, by object size.**
    ///
    /// Focused things used to grow in six steps (1.03 · 1.04 · 1.06 · 1.08 · 1.10 ·
    /// 1.12), and only 1.08 was a token. Six numbers for **one** statement ("the
    /// remote is here") grew rather than were designed; whoever changes one changes a
    /// fifth of the app without knowing.
    ///
    /// **The criterion is how far the outline travels**, not the percentage. A
    /// percentage says nothing on a TV: 8 % on a 60 pt profile circle is five points,
    /// invisible from three meters, while on a 760 pt wide row it is sixty-one. So
    /// the **longest side** is measured, and the growth should land in the same range
    /// everywhere, about 6 to 25 pt:
    ///
    ///     Level               Value   longest side   Examples                        Growth
    ///     focusMagnifierSmall      1.10    up to 120      profile circle 60, icon button 88   +6 … +9
    ///     focusMagnifier           1.06    120 to 500     chip 180, button 250,
    ///                                                poster 312, landscape tile 448  +11 … +27
    ///     focusMagnifierWide      1.03    from 500       bar row 620,
    ///                                                device row 760                  +19 … +23
    ///
    /// Small things grow more, large ones less. Before it was the reverse: the
    /// profile circle at 1.12 **and** the tile at 1.08 had the big growth, the chips
    /// at 1.06 the small.
    ///
    /// **Only scaling, never a fixed amount added.**
    ///
    /// Free-standing images additionally get a ring (`ProfileStyle`,
    /// `AccountStripStyle`): an image cannot brighten like a tile, and six points of
    /// growth alone are too quiet at three meters.
    ///
    /// No shadow, no parallax, no flash: Apple's card jumps much further and visually
    /// pushes the neighbors away in a dense row.
    static let focusMagnifierSmall: CGFloat = TVSpec.focusMagnifierSmall
    /// The base value: tiles, posters, buttons, chips, tabs, everything between 120
    /// and 500 pt longest side. On a tile it is the only thing that marks focus: no
    /// ring, no surface, no shadow.
    static let focusMagnifier: CGFloat = TVSpec.focusMagnifier
    /// Rows and boards from 500 pt wide. Three percent is already twenty points
    /// there, the same visible movement as ten percent on a profile circle.
    static let focusMagnifierWide: CGFloat = TVSpec.focusMagnifierWide
    /// The calm surface that means focus wherever there is no button: list rows,
    /// chips, episode rows. White is reserved for action buttons, where it is the
    /// iPhone's primary button.
    static let focusArea = Color.white.opacity(TVSpec.focusAreaOpacity)

    /// Focus changes should take effect immediately; the remote is slow enough
    /// already.
    ///
    /// **"Reduce Motion" applies here too.** Focus itself stays visible; only the
    /// curve becomes short and linear, as on the iPhone.
    static var focusAnimation: Animation {
        motionReduced ? .linear(duration: TVSpec.reducedDuration) : .easeOut(duration: TVSpec.focusDuration)
    }

    /// How content appears once it has arrived, the same curve as on the iPhone.
    /// **Nothing appears hard**: images fade in, content replaces placeholders.
    ///
    /// **A spring, not a fixed curve:** a fixed duration cannot be interrupted, and
    /// `.smooth` does not overshoot and keeps the characteristic.
    static var reveal: Animation {
        motionReduced ? .linear(duration: TVSpec.focusDuration) : .smooth(duration: TVSpec.revealDuration)
    }

    /// **A fixed curve that respects Reduce Motion.** On the iPhone `Theme` reads the
    /// setting centrally, and every curve then returns a short linear fade. Here the
    /// curves go through this one switch, which keeps their own duration.
    static func motion(_ curve: Animation) -> Animation {
        motionReduced ? SwiftlyMotion.reduced : curve
    }

    // MARK: - Page transitions

    /// Cross-fade between two sections.
    ///
    /// A pure fade, no offset; the system bar on tvOS does no more either. `easeInOut`
    /// because something happens at both ends: one thing leaves, the other arrives.
    ///
    /// The player controls come and go, and everything attached to them (the technique
    /// badge) with the same curve.
    static var controlsFade: Animation {
        motion(SwiftlyMotion.standard)
    }

    /// The breathing of a placeholder. Call only when motion is allowed; an endless
    /// pulse has no reduced version, it stands still instead.
    static let pulsate = Animation.easeInOut(duration: SwiftlyTokens.Motion.skeleton.response).repeatForever(autoreverses: true)

    static var pagesSwitch: Animation {
        motionReduced ? .linear(duration: TVSpec.focusDuration) : .easeInOut(duration: TVSpec.pagesSwitchDuration)
    }

    // MARK: - Type — Apple TV

    /// **Exactly double the iPhone**: one rule instead of a second table.
    ///
    /// It used to follow Apple's tvOS ramp (57 / 38 / 31 / 29 / 27 / 25 / 21). None
    /// of those values was double, and `tile` still carried the old 14 as its
    /// template. Changing a level on the iPhone changes the TV with it; that is the
    /// point of the rule.
    static let titleLarge = Font.app(size: CGFloat(SwiftlyDesignTokens.Tv.textTitleLargeSize), weight: .bold)       // token text.title-large: 48/700 (was 56)
    /// Shared pages ask for the growing title (`TitleMark`); the TV has no Dynamic Type, so it is the same step.
    static let titleLargeScaled = titleLarge
    /// The title in the home and detail header: the large step, semibold (element-28 Änderungen 2).
    static let titleHero = Font.app(size: CGFloat(SwiftlyDesignTokens.Tv.textTitleLargeSize), weight: .semibold)
    enum JerkKind { case lightweight, medium }
    /// No haptics on the TV (shared tile menus call it on press).
    @MainActor
    static func jerk(_ art: JerkKind) {}
    static let subpageTitle = Font.app(size: CGFloat(SwiftlyDesignTokens.Tv.textTitleSubpageSize), weight: .bold) // token text.title-subpage: 48/700 (was 44/600)
    /// Row and group headings: 44 bold, the step the new design gave them so a heading
    /// reads as one above the tiles from three meters.
    static let rail      = Font.app(size: 44, weight: .bold)   // iOS 22
    static let section = Font.app(size: 44, weight: .bold)
    static let categoryLarge = Font.app(size: 34, weight: .semibold)  // iOS 17
    static let button      = Font.app(size: 30, weight: .semibold)   // iOS 15
    static let body    = Font.app(size: 30)                      // iOS 15
    static let tile     = Font.app(size: 26, weight: .medium)     // iOS 13
    static let tileFocused = Font.app(size: 26, weight: .semibold)
    static let small      = Font.app(size: 24)                      // iOS 12
    static let group     = Font.app(size: 22, weight: .semibold)   // iOS 11
    static let badge   = Font.app(size: 20, weight: .semibold)   // iOS 10

    // MARK: Tracking — the em value from the type scale times the point size
    /// 56 · −0.021 em
    static let lockTitle      = SwiftlyDesignTokens.Tv.textTitleLargeTracking
    /// 44 · −0.014 em
    static let lockSubpage = SwiftlyDesignTokens.Tv.textTitleSubpageTracking
    /// 34 · −0.008 em
    static let lockCategory     = -0.272
    /// 22 · +0.14 em
    static let lockGroup     = 3.08
    /// 20 · +0.10 em
    static let badgeLock   = 2.0

    /// **Tracking of the row heading.** −0.012 em at 44 pt.
    static let lockRail = -0.528
    static let lockSection = -0.528
}

// MARK: - Image

// `Picture` (the image of a tile or a page head) is the shared view in `Sources/Shared/Picture.swift`; it used to be
// copied here. It reads `Theme.corner`, `SwiftlySkeleton` and `TileProgress` from this target.

// MARK: - Small parts

// `RailTitle`, `Badge`, `Loader` and `ProfileCharacter` live in
// `Sources/Shared/Components.swift`. They used to exist three times (here, iOS,
// macOS) because `Shared/Style.swift` mixed iPhone dimensions with neutral
// building blocks, so this target could not include the file. Copies drift
// apart.
//
// **The dimensions stay here, the building blocks don't.** The shared block
// takes them as parameters and each target passes its own.

/// The proofs of an info row (rating, age rating, Direct Play), **without a stack
/// of their own**.
///
/// They sit directly in the row they are placed in: in the head block next to
/// "2019 · 1 h 52 min", in the `ProofRow` on their own. A nested stack kept its
/// spacing even when empty, and the badges behind it ended up 24 or 48 apart
/// depending on the neighbor. Now each badge is a child of the row, and what is
/// missing costs no spacing.
///
/// **One shell for all three** (`ProofMark`). The age rating was a `Badge`
/// with its own dimensions: the same kind of info, a different element.
struct ProofMarks: View {
    var directPlayFlag: Bool = false
    var hint: String?
    var rating: Double?
    var sharing: String?
    /// The proof comes last.
    ///
    /// On the detail head the row runs "year · runtime", rating, age rating, proof:
    /// the facts about the title first, the statement about **playback** last. In the
    /// playback sheet it is reversed: there the proof is the reason the row exists at
    /// all.
    var proofLast = false
    /// **A free proof instead of the playback plan**: on the Seerr page the status of
    /// the request, in the same shell as Direct Play and the rating. Like
    /// `ProofRow.eigen` on the iPhone.
    var own: (symbol: String, word: String, color: Color)? = nil

    var body: some View {
        if !proofLast { proof }
        // In the same shell as Direct Play; otherwise the rating would be the only bare
        // item in the row.
        if let rating {
            ProofMark(symbol: "star.fill",
                       word: Text(verbatim: SwiftlyCore.ratingText(value: rating, language: AppCore.language)),
                       color: Theme.fontQuiet, weight: .semibold)
        }
        if let sharing {
            ProofMark(word: Text(verbatim: sharing), color: Theme.fontQuiet)
        }
        if proofLast { proof }
    }

    @ViewBuilder
    private var proof: some View {
        if let own {
            ProofMark(symbol: own.symbol, word: Text(verbatim: own.word),
                       color: own.color, weight: .semibold)
        } else if directPlayFlag {
            // Semibold, not `.heavy`, as on the iPhone. Extra bold would be a fourth weight,
            // one too many.
            ProofMark(symbol: "checkmark", word: Text("Direct Play"),
                       color: Theme.accent, weight: .semibold)
        } else if let hint {
            ProofMark(symbol: "exclamationmark.triangle.fill", word: Text(hint),
                       color: Theme.warning, weight: .regular)
        }
    }
}


/// **The one shell** for rating, age rating and proof.
///
/// **Why a badge and not loose text.** Symbol and word stood bare on the
/// background, with the age rating next to them as an outlined pill: two shapes
/// for two facts of equal weight. Now all three share the same shape; the color
/// says which kind of info it is.
///
/// **The height is set, not derived** (see `Theme.markHeight`), so the age rating
/// without a symbol is exactly as high as the rating with one.
///
/// Fifteen percent tint, no fill: the white focus stays the only filled surface
/// on screen. Corner `cornerSmall`: 14 on 40 is 0.35, the ratio of the iPhone badge
/// (8 on 24).
struct ProofMark: View {
    var symbol: String?
    let word: Text
    let color: Color
    var weight: Font.Weight = .semibold

    /// Design chips: neutral ones are white text on white .12, Direct Play accent text on
    /// the quiet accent surface; other tones keep their 15 percent tint.
    private var neutral: Bool { color == Theme.fontQuiet }
    private var fill: Color {
        if neutral { return Color.white.opacity(0.12) }
        if color == Theme.accent { return Theme.accentQuiet }
        return color.opacity(0.15)
    }

    var body: some View {
        HStack(spacing: Theme.markCharacterSpacing) {
            if let symbol {
                Image(icon: symbol)
                    .font(.app(size: Theme.markCharacter, weight: weight))
                    .accessibilityHidden(true)
            }
            word.font(Theme.markFont)
        }
        .lineLimit(1)
        .foregroundStyle(neutral ? Theme.font : color)
        .padding(.horizontal, Theme.markInner)
        .frame(height: Theme.markHeight)
        .background(fill, in: RoundedRectangle(cornerRadius: SwiftlyTokens.Radius.control, style: .continuous))
    }
}

/// The loading ring at TV size: 68 instead of the phone's 34.
///
/// Like `Badge.far` only a set of numbers. The shared block also draws the
/// faint background ring.
extension Loader {
    static var far: Loader { Loader(size: 68, strength: 5) }
}

/// **One wording for "the server did not answer", not thirteen.**
///
/// The same `Leerzustand` that library, Home and Search show, instead of a copy
/// in every file (series page, person page, genre picker, Seerr page). Copying it
/// several times is several chances for one of them to sound different.
///
/// `address` is optional: on a Seerr page Jellyseerr was silent, not the own
/// server, and the wrong address in the sentence would send the user looking in
/// the wrong place.
struct DisturbState: View {
    let model: AppModel
    var address: String?
    var trouble: Trouble = .unreachable
    var retry: (() -> Void)?

    var body: some View {
        let copy = trouble.copy(server: address ?? model.serverAddress ?? String(localized: "Der Server"))
        SwiftlyStatusPage(
            .offline, symbol: "externaldrive.badge.xmark",
            title: copy.title,
            text: copy.text,
            primary: retry.map { perform in (title: LocalizedStringKey("Erneut versuchen"), perform: perform) })
    }
}

/// **The same notice over rows that are already there** (the stored Start page, shown at once, when the
/// server then does not answer). Where `DisturbState` is a whole page, this one stands at the top of the page
/// with the rows below it, left-aligned like the page, and the retry button waits while a retry runs.
struct DisturbNotice: View {
    let model: AppModel
    var trouble: Trouble = .unreachable
    /// A retry is on its way: the button waits instead of vanishing.
    var loads = false
    let retry: () -> Void

    var body: some View {
        let copy = trouble.copy(server: model.serverAddress ?? String(localized: "Der Server"))
        HStack(alignment: .top, spacing: SwiftlyTokens.TV.Spacing.sm) {
            Image(icon: "externaldrive.badge.xmark", size: TVSpec.statusGlyph)
                .foregroundStyle(Theme.fontVeryQuiet)
            VStack(alignment: .leading, spacing: SwiftlyTokens.TV.Spacing.sm) {
                Text(copy.title)
                    .font(Theme.rail)
                    .foregroundStyle(Theme.font)
                Text(copy.text)
                    .font(Theme.body)
                    .foregroundStyle(Theme.fontQuiet)
                    .frame(maxWidth: TVSpec.messageWidth, alignment: .leading)
                Button("Erneut versuchen", action: retry)
                    .buttonStyle(.tv())
                    .disabled(loads)
            }
        }
        .transition(.opacity)
    }
}


// MARK: - Header gradient


/// Whether the Filme/Serien grid is scrolled under the tabs; the soft shade shows only then.
@MainActor @Observable
final class LibraryScroll {
    static let shared = LibraryScroll()
    var scrolled = false
}


// MARK: - Notices

// MARK: - Wrapping row

