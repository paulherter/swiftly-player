import SwiftlyDesign
import JellyfinKit
// Music targets do not link the Player's core.
#if !SWIFTLY_MUSIC
import enum SwiftlyCore.Trouble
import func SwiftlyCore.moodDecay
import func SwiftlyCore.ratingText
import func SwiftlyCore.ruleAgeBadge
#endif
import SwiftUI
#if canImport(UIKit)
import UIKit
#elseif canImport(AppKit)
import AppKit
#endif

/// Dimensions, font sizes and building blocks for the iPhone. The colors live in
/// `Colors.swift` because both platforms share them.
///
/// Deliberately not using iOS standard materials: no `.ultraThinMaterial`, no
/// glass effects, no system backgrounds. Surfaces are flat and opaque so that
/// the artwork is the only color in the room.
#if !os(tvOS) // the TV has its own values for these names (Sources/tvOS/TVStyle.swift)
extension Theme {

/// **What replaces every curve under "Reduce Motion".**
///
/// Apple replaces motion not with stillness but with a short crossfade; a hard
/// cut would be worse than gentle motion. The 0.14 seconds used to be spelled
/// out four times in the curves below: one role, four places, and anyone
/// writing a fifth curve would type it a fifth time. On iPhone the fade lives in
/// `SwiftlyMotion.reducedFade`, beside the role table.
static let fadeReduced: Animation = SwiftlyMotion.reducedFade   // the one Reduce Motion fallback of the role aliases: ease-out 0.14 s, never a spring

/// Opacity of a pressed button: token `state.pressed-opacity` (1.0, the press only scales); the other platforms keep 0.85.
#if os(iOS)
static let pressedOpacity: Double = SwiftlyDesignTokens.Touch.statePressedOpacity
#else
static let pressedOpacity: Double = 0.85
#endif
/// Release of a press: the `press` role.
static let pressRelease: Animation = SwiftlyMotion.press

    /// How a section changes: the content arrives from slightly too small a
/// scale and fades in.
///
/// **Very subtle, on purpose.** 0.97 and 0.22 seconds: you don't see it, you
/// feel it. This is exactly what iOS does when switching tabs, and it is why a
/// switch there feels soft instead of like a cut.
static var sectionSwitch: Animation {
    motionReduced ? fadeReduced : SwiftlyMotion.section
}
/// How compressed the incoming section starts out.
///
/// **0.995, corrected downward three times.** At 0.97 the top edge of an
/// 844 pt page moved twelve points inward, at 0.99 still four; both were
/// visible as an edge. Two points is the limit where the motion still works and
/// nothing stands out.
static var sectionMetric: CGFloat { motionReduced ? 1 : 0.995 }

/// How content appears once it has arrived from the server.
///
/// **The loading spinner is gone from the UI.** It sat on every page that
/// fetches something, and a spinning ring only says "wait": it shows neither
/// what is coming nor how much. In its place are placeholders shaped like the
/// coming content, and once it arrives it is crossfaded in.
static var reveal: Animation {
    Motion.change
}

/// How a progress arc follows a new value: **linear**, so it does not
/// accelerate and brake on every update, and just under half a second so it
/// runs calmly and never falls back. Under Reduce Motion it simply jumps to the
/// new value.
static var progressTravel: Animation? {
    motionReduced ? nil : progressTravelCurve
}
/// A bar that follows a value is a linear glide, not a spring: no token describes it, and a spring would stop and start on every update.
static let progressTravelCurve: Animation = SwiftlyMotion.glide
/// The breathing of a loading placeholder (0.9 s each way). No motion token describes a loop; the call sites stop it under Reduce Motion and in the gates.
static let pulseBreath: Animation = SwiftlyMotion.breath
/// The cross-fade of an image's tone colours (0.55 s). No token is this slow and it is a colour wash, not a movement.
static let toneCrossfade: Animation = SwiftlyMotion.crossfade
/// Endless loops stand still under Reduce Motion, and in the gate runs (`GATES_OUT` is set), so two still frames of one page can be compared.
static var loopsStopped: Bool {
    motionReduced || ProcessInfo.processInfo.environment["GATES_OUT"] != nil
}

/// How a sheet slides in from the bottom.

/// How a sheet slides in from the bottom.
    ///
    /// **Matched to Apple's sheet, not guessed.** Fast approach, no overshoot:
    /// the same curve `.sheet` shows. It lives here and not at the call sites,
    /// otherwise four sheets would have four curves.
    static var sheetMotion: Animation {
        Motion.sheet
    }

    /// **A row that responds to the press, not only to the release.**
    ///
    /// `onTapGesture` has no pressed state: nothing happens between touch-down and
    /// release, and that tenth of a second decides whether a surface feels awake.
    /// Apple therefore puts the feedback on the press; `apple-design` calls this the
    /// point where the feeling of immediacy "falls off the cliff".
    ///
    /// **Rows dim, buttons shrink.** A full-width row that contracts looks like a
    /// bug; a small button that only changes color feels dull. Hence two styles
    /// instead of one.
    /// **The press is instant, the release may fade out.**
    ///
    /// Making both equally fast was the first instinct and is wrong: feedback to
    /// the finger must have no duration, since every millisecond there is one where
    /// immediacy is lost. Going back, on the other hand, is a system response and
    /// may be soft. `nil` here explicitly means "no animation", not "default".
    static func pressCurve(_ pressed: Bool) -> Animation? {
        // easeOut, not linear: the release should run out, not stop abruptly.
        pressed ? nil : Theme.pressRelease
    }

    /// Row press: the package's wash press style.
    typealias PressRow = SwiftlyWashPressStyle

    /// Button press with the optional onDown hook: the package's press style.
    typealias PressButton = SwiftlyPressStyle

    /// **A short tap to confirm.**
    ///
    /// Apple's "Designing Fluid Interfaces" treats haptics not as decoration but as
    /// a second channel of the same feedback: motion says *what* happens, the tap
    /// says *that* it happened. Without it, a button that triggers a network request
    /// feels indecisive.
    ///
    /// **Phone only.** A TV has nothing that could vibrate, and on the Mac it only
    /// exists under the trackpad, where it would be more irritating than helpful on
    /// a button.
    ///
    /// It fires on the **press**, not after the server's reply: a tap that arrives
    /// half a second later no longer feels connected to anything.
    /// `erfolg` used to exist as a third case and was never triggered; a message the
    /// server confirms comes too late for a tap (see above: it fires on press).
    /// Removed instead of left standing as an offer.
    enum JerkKind { case lightweight, medium }

    @MainActor
    static func jerk(_ art: JerkKind) {
        #if os(iOS)
        // Haptics stay on under Reduce Motion (as in Apple's apps); the one place is `SwiftlyHaptics`.
        SwiftlyHaptics.tap(art == .lightweight ? .light : .medium)
        #endif
    }

    /// **Has the user turned on "Reduce Motion"?**
    ///
    /// Apple then replaces motion with a crossfade, not with stillness; a hard cut
    /// would be worse than gentle motion. So the curves above return a short linear
    /// fade in this case, and `sectionMetric` falls back to 1 so nothing scales at
    /// all.
    ///
    /// **Central here, not at 31 call sites.** `einblenden` alone appears 31 times
    /// in the code; asking at each site would be exactly the kind of duplication
    /// that drifts apart later.
    static var motionReduced: Bool {
        #if canImport(UIKit)
        return UIAccessibility.isReduceMotionEnabled
        #elseif canImport(AppKit)
        return NSWorkspace.shared.accessibilityDisplayShouldReduceMotion
        #else
        return false
        #endif
    }

    // MARK: Dimensions - iPhone

    /// **The corner scale: four numbers, and the larger the surface, the rounder.**
    /// It used to be not a rule but four numbers at forty places; as a result the
    /// info box on the Seerr page took the field radius although it is a surface.
    /// Whoever builds something new takes the number that fits the kind of thing,
    /// not the one that happened to be nearby.
    ///
    /// | What | Corner | |---|---| | Button, poster, tile | 10 | | Field, input
    /// | 12 | | Surface, sheet, panel | 16 | | Chip, hint | capsule |
    ///
    /// **Rounded up once by four points.** It used to be 6/8/10/12, and a
    /// two-point difference between two things standing side by side is read not as
    /// a hierarchy but as a mistake.
    ///
    /// Button and tile therefore carry the **same** corner: both are small objects,
    /// and the hierarchy only starts above them.
    #if os(iOS)
    static let corner: CGFloat = SwiftlyCorner.control   // token radius.control
    #else
    static let corner: CGFloat = 10
    #endif
    /// Posters and tiles: the same corner as a button.
    #if os(iOS)
    static let cornerTile: CGFloat = SwiftlyTokens.Radius.tile   // token radius.tile
    #else
    static let cornerTile: CGFloat = 10
    #endif
    /// Search and input fields.
    #if os(iOS)
    static let cornerField: CGFloat = SwiftlyTokens.Radius.field   // token radius.field
    #else
    static let cornerField: CGFloat = 10
    #endif
    /// **Width of the audio and subtitle columns in the player.** "Russian · AC-3 · 5.1"
    /// and "English · Forced · SRT · File" fit; 210 cut them after the codec. Two
    /// columns of 300 stand side by side in a landscape iPhone. The Mac has its own
    /// value (`Sources/macOS/Style.swift`).
    static let trackColumnWidth: CGFloat = 300
    static let trackColumnWidthPad: CGFloat = 360

    /// **The small corner, for things under 34 pt height.** The corner grows with
    /// the thing: 10 on a height of 48 is 0.21, and the same ratio gives 8 on a
    /// height of 30. Used by the tier field and the badges.
    static let cornerSmall: CGFloat = 8
    /// What counts as a surface of its own: the panel, info boxes.
    ///
    /// **Not the sheet from below**: that takes `cornerSheet` (28) and used to be
    /// listed here as an example anyway. Whoever read the note instead of looking at
    /// the building block built a sheet with 16.
    #if os(iOS)
    static let cornerArea: CGFloat = SwiftlyCorner.area   // token radius.area
    #else
    static let cornerArea: CGFloat = 16
    #endif

    /// **The card: 14.** It used to carry `eckeFlaeche` (16) and was therefore as
    /// round as a sheet: two kinds of object with one corner. 14 stands in the
    /// ladder for cards and groups.
    #if os(iOS)
    static let cornerCard: CGFloat = SwiftlyCorner.card   // token radius.card
    #else
    static let cornerCard: CGFloat = 16
    #endif

    /// **The sheet from below: 28.** It carried 16 and so looked more angular than
    /// every system sheet next to it.
    #if os(iOS)
    static let cornerSheet: CGFloat = SwiftlyTokens.Radius.sheet   // token radius.sheet (iPhone value: screen corner minus 8)
    #else
    static let cornerSheet: CGFloat = 28
    #endif
    /// **One side margin per sheet**: heading, groups, buttons and texts start and end on
    /// this line (the row of look icons may sit further out on purpose).
    #if os(iOS)
    static let sheetInset: CGFloat = SwiftlyTokens.Spacing.sheetInset   // token space.sheet-inset
    #else
    static let sheetInset: CGFloat = 24
    #endif
    /// Side margin of a page. iPhone/iPad: token `space.page` (touch set, 20); the other Apple platforms keep their own 18 until their migration.
    #if os(iOS)
    static let edgeSpacing: CGFloat = SwiftlyTokens.Spacing.page
    #else
    static let edgeSpacing: CGFloat = 18
    #endif
    static let tileSpacing: CGFloat = 12
    #if os(iOS)
    static let railsSpacing: CGFloat = SwiftlyTokens.Spacing.railGap   // token space.rail-gap
    #else
    static let railsSpacing: CGFloat = 40
    #endif

    /// Posters are portrait everywhere, 2:3. Reduced from 132 × 198: the tiles were
    /// too bulky, and more fit side by side.
    static let tileWidth: CGFloat = 116
    static let tileHeight: CGFloat = 174

    /// Hero image on the detail pages, the **same** for movies and series.
    static let heroHeightValue: CGFloat = 350

    /// The large photo of a person page (design "Person B": 452 high). Token wish: Size.personPhoto.
    static let personPhotoHeight: CGFloat = 452

    /// Height of the navigation bar without the home-indicator area.
    /// It is the token `size.tab-bar` (83, with the 34 pt home-indicator area) minus that area.
    #if os(iOS)
    static let stripHeight: CGFloat = SwiftlyTabTheme.stripHeight
    /// Room a page with the bar keeps under its last line (above the safe area), so it ends above the bar's veil. `above`: the mini
    /// player on the strip.
    @MainActor static func scrollRoom(above: CGFloat = 0) -> CGFloat { SwiftlyTabTheme.scrollRoom(above: above) }
    #else
    static let stripHeight: CGFloat = 54
    @MainActor static func scrollRoom(above: CGFloat = 0) -> CGFloat { stripHeight + 12 + above }
    #endif
    // Round 2 system sizes.
    #if os(iOS)
    static let controlHeight: CGFloat = SwiftlyTokens.Size.controlHeight   // token size.control-height
    static let primaryHeight: CGFloat = SwiftlyTokens.Size.primaryHeight   // token size.primary-height
    #else
    static let controlHeight: CGFloat = 56
    #endif
    static let rowHeight: CGFloat = SwiftlyTokens.Size.rowHeight
    static let rowIconWidth: CGFloat = 26
    static let rowTitleSize: CGFloat = 17
    static let chevronSize: CGFloat = 13
    static let rowSymbolSize: CGFloat = 20
    /// Vertical padding of every settings row (Profile, Settings, all sub pages). Design prototype "Prototyp": 14 above and below
    /// (2-line row 66, 1-line row 21 + 28); the same constant in every row type so no page drifts.
    static let rowPadV: CGFloat = SwiftlyTokens.Spacing.rowPadV
    /// Radius of the detail page's main button: token `radius.button` (16).
    static let primaryDetailCorner: CGFloat = SwiftlyTokens.Radius.button
    /// Thin watched line inside the detail page's main button (token `size.button-progress`, 3 pt; accent on a black 8 % track).
    static let primaryProgressHeight: CGFloat = SwiftlyTokens.Size.buttonProgress
    static let gridRowGap: CGFloat = 32
    #if os(iOS)
    static let groupTop: CGFloat = SwiftlyTokens.Spacing.groupTop   // token space.group-top
    #else
    static let groupTop: CGFloat = 48
    #endif
    static let firstGroupTrim: CGFloat = 20
    static let cardGap: CGFloat = 32
    /// Where the way back stands on every page: the 44 pt target 2 pt past the page margin, so its glass circle sits on the
    /// margin, exactly as on the film and series pages. Trailing
    /// buttons of a pushed header mirror it.
    #if os(iOS)
    static let backInset: CGFloat = edgeSpacing - (SwiftlyTokens.Size.controlHeight - SwiftlyTokens.Size.playerGlass) / 2
    #else
    static let backInset: CGFloat = 2
    #endif
    /// A root page's header without a way back: the old inset, so its title does not move.
    static let rootHeaderInset: CGFloat = 2
    static let actionSymbol: CGFloat = 22
    /// Player overlay controls: one weight everywhere, and one size for the large
    /// centered symbols (skip, hint). Small controls use the device's `mass.symbol`.
    static let overlayWeight: Font.Weight = .medium
    static let overlaySymbolLarge: CGFloat = 32
    /// From the top of the stall loader (play/pause spot) to the connection hint below it: the loader's 34 pt plus a gap.
    static let stallHintGap: CGFloat = 58
    static let actionGap: CGFloat = 16
    static let blockGap: CGFloat = 20
    #if os(iOS)
    static let heroRowWidth: CGFloat = SwiftlyTokens.Size.landscapeWidth   // token size.landscape-width
    static let heroRowHeight: CGFloat = SwiftlyTokens.Size.landscapeHeight   // token size.landscape-height
    #else
    static let heroRowWidth: CGFloat = 280
    static let heroRowHeight: CGFloat = 158
    #endif
    static let castSize: CGFloat = 88
    static let castWidth: CGFloat = 88
    static let episodeWidth: CGFloat = 148
    static let episodeWidthOngoing: CGFloat = 168
    static let episodeHeight: CGFloat = 83
    static let emptyDisc: CGFloat = 120
    static let emptySymbol: CGFloat = 52
    static let emptyTextWidth: CGFloat = 300
    static let tabIconHeight: CGFloat = 26

    /// **The path along which the value row closes and releases.**
    ///
    /// 30 pt pill height plus the 14 spacing above it.
    static let valueRailsDistance: CGFloat = 44

    // MARK: Dimensions - iPad

    /// The bar sits on the **left** on iPad, not on top.
    ///
    /// The TV has it on top, and the temptation to copy that was big. But there a
    /// remote control is used, so reachability doesn't matter. On a held iPad the
    /// top edge is the worst spot of all. What comes from the TV is therefore the
    /// composition of the pages, not the grip height.
    ///
    /// 88 pt, because the wordmark at 20 pt height is 59 wide and fits with 14 pt
    /// of air on each side.
    static let sidebarWidth: CGFloat = SwiftlyTabTheme.railWidth
    /// The iPad profile's list column: element-18 drew 340, which was too narrow to fit the
    /// switch button at the top of the profile.
    static let profileListWidth: CGFloat = 420
    /// **Room above the header in a place sheet** (Profil, Merkliste on the phone). A sheet has no status bar inside, so
    /// the title and the X sat on the card's top edge.
    /// Apple's large-title sheets start their row below the grabber area, about 16 pt under the edge.
    static let placeSheetTop: CGFloat = SwiftlyTokens.Spacing.lg
    /// iPhone Duo, closed: the room the system's clock and Wi-Fi take at the top of the right edge; the vertical bar starts
    /// below it. The system gives no number for it, so this is measured on the display.
    static let duoStatusClosed: CGFloat = 153
    /// The closed Duo's rail group stands in the middle between the bottom of the Wi-Fi ring and the screen's bottom edge
    /// (less its safe area): the same room above and below.
    @MainActor
    static func duoRailTop(height: CGFloat, items: Int) -> CGFloat {
        let bottom = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }.first?
            .windows.first(where: \.isKeyWindow)?.safeAreaInsets.bottom ?? 0
        let room = height - duoStatusClosed - bottom
        return duoStatusClosed + max((room - CGFloat(items) * SwiftlyTabTheme.railTab) / 2, 0)
    }
    /// **The Duo's one axis**: the middle of the system's block of clock and Wi-Fi, 65 pt from the top
    /// edge, measured on the display. The search field, the profile picture, the sidebar's first row and the clock lie on it.
    static let duoAxis: CGFloat = 65
    /// The top of the wide layouts' search row: on the Duo's inner display it is set so the row's middle lies on the axis,
    /// elsewhere it is the screen's top gap.
    @MainActor
    static func padRowTop(gap: CGFloat) -> CGFloat {
        innerDisplay ? duoAxis - SwiftlyTokens.Size.controlHeight / 2 : gap
    }
    #if os(iOS)
    /// iPad and Mac: way back, search field and profile stand in one row on every page (`PadTopSearch` with its way back).
    @MainActor
    static func topRow(wide: Bool) -> Bool { wide && atPad }
    /// The room above that row inside the safe area. On the Mac the row stands level with the traffic lights, 16 under the window's
    /// edge like at its sides: the hidden title bar's room (`MacTopRoom`) is taken back. **32, not 32 / 0.88**: inside a
    /// navigation stack UIKit hands the title bar on as 32 layout points; `MacScale`'s larger measure only reaches what stands
    /// outside one (the sidebar).
    static func topRowTop(gap: CGFloat) -> CGFloat {
        #if targetEnvironment(macCatalyst)
        SwiftlyTopRow.edge - MacTopRoom.height
        #else
        gap
        #endif
    }
    #endif
    /// The sidebar's first row: its middle on the axis on the Duo's inner display.
    @MainActor
    static func sidebarFirstRow(gap: CGFloat) -> CGFloat {
        innerDisplay ? duoAxis - SwiftlyTabTheme.sidebarRow / 2 : sidebarTop + gap
    }

    /// Side margin on the wide layout. Between iPhone (18) and TV (80); on the TV
    /// half of the 80 is overscan at the screen edge, which doesn't exist here.
    ///
    /// iPad and Mac: 16, the same as the top row keeps to the window's edges, so headings start on the way back's line. The
    /// Duo's inner display keeps its 28.
    #if os(iOS)
    static let edgePageWide: CGFloat = MainActor.assumeIsolated { atPad } ? SwiftlyTopRow.edge : playerSideWide
    #else
    static let edgePageWide: CGFloat = playerSideWide
    #endif
    /// The big player's own side margin on wide layouts: its controls stay where they are.
    static let playerSideWide: CGFloat = 28

    /// Hero image on the wide layout.
    ///
    /// Sized by the **content**, not the screen: poster 252 plus 40 below plus 128
    /// of air above. On the TV the hero fills the whole 1080 pt, and that works
    /// there; at 768 full height would only mean scrolling to reach the description.
    static let heroHeightWide: CGFloat = 420

    /// Poster on the wide layout's detail pages: 2:3 as everywhere.
    static let heroPosterWidth: CGFloat = 168
    static var heroPosterHeight: CGFloat { heroPosterWidth * 1.5 }

    /// Target width of a tile in the grid. Feeds into `columns(usableNow:wide:)`.
    ///
    /// Narrow 104, and this is not freely chosen: it makes the formula yield exactly
    /// three columns on **every** iPhone, from 375 (SE) to 440 (Pro Max). The shipped
    /// behavior stays exactly as it is.
    ///
    /// Wide 124. With 104 on iPad, nine columns came out and thus tiles of 104 pt,
    /// **narrower than on iPhone**, where they measure 110. The smallest posters on
    /// the biggest screen was visibly wrong at first glance.
    /// iPad 160 (element-18 „Filme“: six columns in landscape, four upright); 124 left the posters tiny on the big screen
    static func tileTarget(wide: Bool) -> CGFloat { wide ? 160 : 104 }

    /// Width for body text and list rows on the wide layout.
    ///
    /// A description wider than 1036 pt is a line of 140 characters, and an episode
    /// row wider than 1036 pt puts the checkmark half a meter from the title.
    /// Galleries and grids still use the full width; they are for skimming, not
    /// reading.
    static let readWidth: CGFloat = SwiftlyTokens.Size.readWidth   // token size.read-width

    static func margin(wide: Bool) -> CGFloat { wide ? edgePageWide : edgeSpacing }

    /// Where the hairline between two rows starts: after the icon.
    ///
    /// The 52 on iPhone is not freely chosen but margin 18 plus icon 20 plus spacing
    /// 14. With the wide margin that becomes 62; whoever changes only the margin and
    /// leaves this number gets lines that shift relative to the text.
    ///
    /// **Not flush with the text, and that is not carelessness but a measurement.**
    /// `SeparatorLine` itself adds `.padding(.leading, edgeSpacing)`, so the line starts
    /// another 18 pt to the right of the text. On iPhone it has always been that way.
    /// This formula yields the same relation on iPad: measured in the simulator, text
    /// at 167, line at 184.
    static func separatorInset(wide: Bool) -> CGFloat { margin(wide: wide) + 34 }

    /// How far below the safe area a page header starts.
    ///
    /// The same value the wordmark in the sidebar uses; otherwise heading and
    /// wordmark sit at different heights, which is immediately visible: the page
    /// starts at the top, the sidebar next to it a bit lower.
    #if os(iOS)
    static let headerTop: CGFloat = SwiftlyTokens.Spacing.headerTop   // token space.header-top
    #else
    static let headerTop: CGFloat = 28
    #endif

    /// The top of a profile's two columns (titles and the X). On the Mac the window's title bar holds the room, so they start on
    /// the top bar's line and the X stands where the profile picture was.
    static func placeHeaderTop(columns: Bool) -> CGFloat {
        #if targetEnvironment(macCatalyst)
        columns ? 0 : headerTop
        #else
        headerTop
        #endif
    }

    /// The room above the sidebar's first row. On the Mac the row starts 60 under the window's edge, so the traffic lights have air
    /// below them (Swiftly Music's sidebar, the same place); the title bar's room above it is part of the 60.
    static var sidebarTop: CGFloat {
        #if targetEnvironment(macCatalyst)
        60 - MacTopRoom.height / MacScale.factor
        #else
        headerTop
        #endif
    }

    /// Tile dimensions of the rows on the home page.
    ///
    /// On iPhone, row and grid measure practically the same (112 vs 110), and on the
    /// TV one number serves both (208). On iPad only the grid grew with the width and
    /// the rows stayed at 112: the same poster was a fifth smaller on the home page
    /// than in the library. One device, two sizes.
    ///
    /// The rows still stay **fixed**: with more room they show more, not bigger. Only
    /// the fixed value differs in the wide layout, chosen in the middle of what the
    /// grid yields there: 126 portrait, 138 landscape.
    static func railsWidth(wide: Bool) -> CGFloat { wide ? 172 : tileWidth }   // the library grid's poster on a 13" iPad (Pruefer 155: 131 vs 175)
    static func railsHeight(wide: Bool) -> CGFloat { railsWidth(wide: wide) * 1.5 }

    /// Horizontal 16:9 for "Continue Watching", about twice as wide as a poster:
    /// the same ratio as on iPhone (236 to 112) and on the TV (448 to 208).
    /// Taken from the tile itself (`SwiftlyTileMetrics`), so the row reserves exactly the picture the tile draws: the iPad's
    /// own 280 x 158 was smaller than the pad tile (341 x 192), and the row's fixed height cut off the line under
    /// "Weiterschauen".
    /// The tile size class a home row draws (the same rule as `AppTile.size`, which the Music target does not have).
    static func railTileSize(wide: Bool) -> SwiftlyTileSize {
        #if os(tvOS)
        .tv
        #elseif os(macOS)
        .mac
        #else
        wide ? .pad : .phone
        #endif
    }
    static func railsLandscapeWidth(wide: Bool) -> CGFloat {
        SwiftlyTileMetrics.picture(.landscape, railTileSize(wide: wide)).width
    }
    static func railsLandscapeHeight(wide: Bool) -> CGFloat {
        SwiftlyTileMetrics.picture(.landscape, railTileSize(wide: wide)).height
    }
    /// Height of the title line of a home row. The real title (20 pt) and its skeleton bar both sit
    /// at the top of this line.
    static let railTitleLine: CGFloat = 28
    /// **One height for a home row, loaded or not.** Title line, 12 spacing, tiles, 8 spacing, text block
    /// (34). `Rail` and `RailsPlaceholder` both take it from here, so the skeleton rows sit exactly where
    /// the loaded rows go and nothing slides down when the content arrives.
    /// Extra air between a rail's heading and its tiles (the TV's focused tile grows up into it).
    static let railHeadGap: CGFloat = 0
    static func railBlockHeight(landscape: Bool, wide: Bool) -> CGFloat {
        railTitleLine + 12 + (landscape ? railsLandscapeHeight(wide: wide) : railsHeight(wide: wide)) + 8 + 34
    }

    /// From this window width on, the play button and the action row sit side by
    /// side. Poster 168 + 32 spacing + about 620 button row + twice the margin make
    /// just under 900.
    static let landscapeHeaderOffWidth: CGFloat = 900

    /// Width for sign-in, server and Quick Connect.
    ///
    /// An input field wider than 1288 pt is no longer a field but a strip, and the
    /// way from the start of the row to the button below is absurd. 420 is the width
    /// these pages have on a big iPhone; a form of three rows needs no more.
    static let formWidth: CGFloat = 420

    /// Below this width the player's three pills and the next-episode button beside them do not fit in the iPad's size.
    static let playerRowNarrow: CGFloat = 640

    /// How many columns fit into the usable width.
    ///
    /// The TV has a constant for this (`gridColumns = 7`), which is enough there:
    /// its screen is always 1920 wide. An iPad is not like that: in split screen only
    /// 320 of it remain.
    ///
    /// At least two. At 320 pt window width three tiles would be 87 pt wide, and
    /// below that a poster is no longer a poster.
    @MainActor
    static func columns(usableNow: CGFloat, wide: Bool) -> Int {
        let raw = (usableNow + tileSpacing) / (tileTarget(wide: wide) + tileSpacing)
        // The Duo's inner display takes the column count whose tile is nearest the target (not the next lower one): 3.9
        // columns of 160 became three posters of 217, far too big; the iPad's rule stays.
        let fit = max(2, innerDisplay ? Int(raw.rounded()) : Int(raw))
        // An iPad held upright next to its sidebar has room for about 2.8 tiles: two posters then come out huge. Three
        // tiles of at least 140 pt are nearer the landscape size than two of 250 (Funde-2, iPad portrait).
        if wide, fit < 3, (usableNow - 2 * tileSpacing) / 3 >= 140 { return 3 }
        return fit
    }

    /// Whether the device is an iPad, regardless of how wide the window currently
    /// is.
    ///
    /// `@MainActor`, and that is not decoration: `UIDevice.current` belongs to the
    /// main actor. Without it this was a non-isolated property accessing main-actor
    /// state, the same class of bug as in the playback hub, only the other way
    /// around. The compiler reported it here because nothing had been promised that
    /// it could have trusted.
    @MainActor
    static var atPad: Bool { UIDevice.current.userInterfaceIdiom.padLike }

    /// **A phone whose screen is as roomy as a small tablet**: the inner display of
    /// iPhone Duo. The idiom stays `.phone` there, so `atPad` says no, yet the
    /// layout, rotation and player must behave like on an iPad.
    ///
    /// Measured by the shorter side of the current screen, not by a device name:
    /// the widest iPhone is 440 points, the Duo's inner display well above 500,
    /// and on its outer display this is false again, so it follows the fold.
    @MainActor
    static var innerDisplay: Bool {
        guard UIDevice.current.userInterfaceIdiom == .phone,
              let bounds = UIApplication.shared.connectedScenes
                  .compactMap({ $0 as? UIWindowScene }).first?.screen.bounds
        else { return false }
        return min(bounds.width, bounds.height) >= 500
    }

    /// Layout, rotation and player of a tablet: an iPad, or the Duo's inner display.
    /// **This, not `atPad`, answers "may I use the room"**; `atPad` stays for what
    /// only an iPad has (window buttons, multitasking).
    @MainActor
    static var roomy: Bool { atPad || innerDisplay }

    /// **A phone-idiom screen without a top safe area (both of the Duo's displays)** still has its corner and camera at the edge: a
    /// page would put its title or the search row on them. One gap for the page headers (`\.screenTopGap`, set in `RootView`), measured from the window, so it follows the fold and is
    /// 0 on every other iPhone and iPad.
    @MainActor
    static var outerScreenTopGap: CGFloat {
        guard UIDevice.current.userInterfaceIdiom == .phone,
              let window = UIApplication.shared.connectedScenes
                  .compactMap({ $0 as? UIWindowScene }).first?.windows.first(where: \.isKeyWindow),
              window.safeAreaInsets.top < 1
        else { return 0 }
        return 30
    }

    // MARK: Type: iPhone

    // Everything one step larger than before; the text was too small.
    // Scale taken from Plex, the exact values are in the canvas under "Maßstab".
    // Ten steps, no more. The ladder is defined in the brand document, section 2;
    // Mac and iPad carry the same one, the TV double.
    #if os(iOS)
    static let titleLarge = Font.app(size: CGFloat(SwiftlyDesignTokens.Touch.textTitleLargeSize), weight: .bold)   // token title.large
    #else
    static let titleLarge  = Font.app(size: 34, weight: .bold)
    #endif
    /// The same title following the system text size like Apple's large title (a page title above flowing text grows
    /// with it, never past it).
    #if os(iOS)
    static let titleLargeScaled = Font.appScaled(size: CGFloat(SwiftlyDesignTokens.Touch.textTitleLargeSize), weight: .bold, relativeTo: .largeTitle)
    #else
    static let titleLargeScaled = Font.appScaled(size: 34, weight: .bold, relativeTo: .largeTitle)
    #endif
    /// **The same size as `titleLarge`.** The title above a hero image *is* the page
    /// title; a second step for the same role only means the wrong one will apply
    /// somewhere eventually. It used to be 27.
    #if os(iOS)
    static let title = Font.app(size: CGFloat(SwiftlyDesignTokens.Touch.textTitleLargeSize), weight: .bold)   // token title.large
    #else
    static let title       = Font.app(size: 34, weight: .bold)
    #endif
    /// **Subpage title.** It was in the ladder but had no token; the
    /// `SubpageHeader` set 22 Semibold as a literal.
    static let subpageTitle = Font.app(size: 28, weight: .bold)
    static let section = Font.app(size: 22, weight: .bold)
    static let rail       = Font.app(size: 20, weight: .semibold)
    /// Sheet heading and detail bar.
    static let categoryLarge = Font.app(size: 17, weight: .semibold)
    static let listTitle = Font.app(size: 15, weight: .semibold)
    static let body     = Font.app(size: 15)
    // **Scaling versions of the same steps.**
    //
    // The spec says: "Body text, lists, settings and empty states follow the system
    // font. Posters, bars and player stay fixed." Exactly these four steps are the
    // ones, and they were all fixed: whoever enlarged the font on the iPhone saw
    // **no change** in settings, profile, downloads, search and all lists. The
    // fixed versions remain alongside: tiles, bars and player need them, otherwise
    // they overflow their frame.
    // Whoever wants one to scale uses `.growing(15, .semibold)` instead of
    // `.font(Theme.listTitle)`: the modifier computes with `@ScaledMetric`, which a
    // `Font` constant cannot.
    /// Title under a poster. It used to be 14; 14 is on no ladder, and the tile
    /// should be quieter than a list row.
    static let tile      = Font.app(size: 13, weight: .medium)
    /// Quiet second line (a role under a name, a date, a count): caption.default, 13 regular. 12 was on no step of the
    /// touch ladder.
    #if os(iOS)
    static let small = Font.app(size: SwiftlyTokens.TypeScale.captionDefault.size)   // token caption.default
    #else
    static let small       = Font.app(size: 12)
    #endif
    /// **Uppercase, +0.14 em tracking, and currently unused.**
    ///
    /// It was the heading above a group. `Gruppentitel` has carried 20 Semibold in
    /// normal case since the rework, and with the search heading the last place that
    /// still set 11 in uppercase is gone. The step stays in the ladder because the type scale
    /// lists it; whoever uses it again should know it is **not** the group heading.
    static let group      = Font.app(size: 11, weight: .semibold)
    static let badge    = Font.app(size: 10, weight: .semibold)
    /// Word badge on a tile ("Beta" on the login picker): 11 Semibold in a 22-pt capsule.
    static let badgeTag = Font.app(size: 11, weight: .semibold)

    // MARK: Tracking
    //
    // **It belongs to the step, not to the call site.** It used to be a literal at
    // seventeen call sites, and the same step carried two values: the row heading
    // -0.24 in the building block and -0.3 in `HomeView`, the sheet heading -0.136
    // here and -0.14 in the profile, the empty state -0.3 at 20 pt instead of -0.24.
    // Not a slip, but the result of the number sitting next to the font call
    // instead of with the font: whoever sets a step estimates the tracking along
    // with it.
    //
    // Every value is the em value from the type scale times the point size.
    /// 28 · −0,021 em
    #if os(iOS)
    static let lockTitle = SwiftlyDesignTokens.Touch.textTitleLargeTracking
    #else
    static let lockTitle      = -0.7
    #endif
    /// 22 · −0,014 em
    #if os(iOS)
    static let lockSubpage = SwiftlyDesignTokens.Touch.textTitleSubpageTracking
    #else
    static let lockSubpage = -0.4
    #endif
    /// 20 · −0,012 em
    #if os(iOS)
    static let lockRail = SwiftlyDesignTokens.Touch.textHeadingRailTracking
    #else
    static let lockRail      = -0.24
    #endif
    #if os(iOS)
    static let lockSection = SwiftlyDesignTokens.Touch.textHeadingSectionTracking
    #else
    static let lockSection = -0.484
    #endif
    /// 17 · −0,008 em
    #if os(iOS)
    static let lockCategory = SwiftlyDesignTokens.Touch.textHeadingCategoryTracking
    #else
    static let lockCategory     = -0.136
    #endif
    /// 11 · +0,14 em
    static let lockGroup     = 1.54
    /// Badge tracking: +0.10 em at 10 pt is 1.0.
    static let badgeLock: CGFloat = 1.0
}

#endif
// MARK: - Wide version

private struct WideKey: EnvironmentKey {
    static let defaultValue = false
}

private struct RoomyKey: EnvironmentKey {
    static let defaultValue = false
}

extension EnvironmentValues {
    /// Enough width to put the detail page's button row **next to** the poster.
    ///
    /// `wide` alone is not enough for that, and that was an expensive mistake: an
    /// iPad in portrait is `regular`, but next to the poster it has only 476 pt.
    /// "Resume at 53 min" plus "From start" plus four action buttons need about 620.
    /// SwiftUI then set the labels vertically, one letter per line.
    ///
    /// On the TV that could not show up: it is always landscape.
    var broad: Bool {
        get { self[RoomyKey.self] }
        set { self[RoomyKey.self] = newValue }
    }

    /// The wide layout: sidebar instead of bottom bar, detail pages composed in
    /// landscape, settings in two columns.
    ///
    /// It is set **once** in `RootView` from size class and device, not recomputed
    /// everywhere. Both conditions are needed: an iPhone Pro Max in landscape also
    /// reports `regular`, and a sidebar would be wrong there. The app is locked to
    /// portrait there anyway, but I don't want to rely on that.
    var wide: Bool {
        get { self[WideKey.self] }
        set { self[WideKey.self] = newValue }
    }
}

/// Width of the system's status column at the right edge of the closed Duo (clock, Wi-Fi), 0 on every other screen.
/// The tab bar stands in it, as a vertical bar (`DuoBar`). Set once in `RootView` from the measured trailing safe area.
private struct StatusColumnKey: EnvironmentKey { static let defaultValue: CGFloat = 0 }

extension EnvironmentValues {
    var statusColumn: CGFloat {
        get { self[StatusColumnKey.self] }
        set { self[StatusColumnKey.self] = newValue }
    }
}

private struct WindowPortraitKey: EnvironmentKey {
    static let defaultValue = false
}

private struct ScreenTopGapKey: EnvironmentKey {
    static let defaultValue: CGFloat = 0
}

extension EnvironmentValues {
    /// Room the page headers keep above them where the screen has no top safe area (the Duo's outer display), see
    /// ``Theme/outerScreenTopGap``. 0 everywhere else.
    var screenTopGap: CGFloat {
        get { self[ScreenTopGapKey.self] }
        set { self[ScreenTopGapKey.self] = newValue }
    }

    /// The app's window is taller than wide (measured in `RootView`, not the screen's orientation: in Split View
    /// and Stage Manager the window and the screen differ).
    var windowPortrait: Bool {
        get { self[WindowPortraitKey.self] }
        set { self[WindowPortraitKey.self] = newValue }
    }
}

// MARK: - Font that scales

/// A font size that follows the system setting.
///
/// `@ScaledMetric` returns exactly the passed number at the default setting, so
/// the design looks unchanged and only grows once someone enlarges the font.
/// That is exactly why there is no switch to Apple's text styles here:
/// `Font.system(.body)` is 17 pt, our body text measures 15, and that would be a
/// visible change for no reason.
///
/// **Deliberately not applied everywhere.** Tiles, the navigation bar and the
/// player controls use fixed point sizes (112 × 168, bar height 54, buttons 44).
/// There a larger font would overflow the frame instead of stretching it. It is
/// applied where the frame goes along: body text, list rows, settings, empty
/// states. The rest is a work block of its own, since it requires going through
/// every fixed height.
struct Growing: ViewModifier {
    @ScaledMetric private var size: CGFloat
    private let weight: Font.Weight
    /// Apple TV pages scale the shared type up (`swiftlyTypeScale`); 1 everywhere else.
    @Environment(\.swiftlyTypeScale) private var pageScale

    init(size: CGFloat, weight: Font.Weight) {
        _size = ScaledMetric(wrappedValue: size, relativeTo: .body)
        self.weight = weight
    }

    /// On the TV nothing on a shared page reads smaller than `TVSpec.textFloor` at 3 m.
    static func floored(_ size: CGFloat, scale: CGFloat) -> CGFloat {
        #if os(tvOS)
        scale > 1 ? max(size, TVSpec.textFloor) : size
        #else
        size
        #endif
    }

    func body(content: Content) -> some View {
        content.font(.app(size: Growing.floored(size * pageScale, scale: pageScale), weight: weight))
    }
}

extension View {
    /// **A hero page draws no system shade under the status bar.** iOS 26 lays a scroll edge effect (a blur in a
    /// `CABackdropLayer`) over the top of every scroll view that runs under the status bar. A backdrop is not rendered
    /// inside the zoom's portal, so on a title page it showed up only once the page had fully opened and vanished the moment
    /// an edge swipe began. The hero picture is the page's top; it flies with the page, nothing else is drawn there.
    func heroEdgeFree() -> some View { swiftlyTopEdgeIsOurs() }
    /// Like `.font(.app(size:weight:))`, except the size follows the system
    /// setting.
    func growing(_ size: CGFloat, _ weight: Font.Weight = .regular) -> some View {
        modifier(Growing(size: size, weight: weight))
    }
}

// The buttons are `SwiftlyButtonStyle` (see ButtonLook.swift).

// MARK: - Small parts

// `ProgressBar` lives in `ProgressBar.swift` (iPhone and Mac share it; the TV draws a taller one).

/// Heading above a group of rows.
///
/// **It existed twice.** Here with tracking 0.7 and `schriftSehrLeise`, in
/// `Einstellungsgruppe` with tracking 1.2 and its own "white 40 %": the same role,
/// two versions, visible side by side on the profile page and in settings. Now
/// one: the wider tracking, because uppercase at 11 pt otherwise crowds together,
/// and the **token** instead of the own number.
/// **A group as a surface of its own.**
///
/// The settings pages used to carry their rows edge to edge between two
/// hairlines. That is the app's older style and looked visibly older next to home
/// and detail; decided for the card because it delimits the group without empty
/// space and because it is the form known from the device.
///
/// **It is the one exception to "at most one filled surface per page".** A
/// settings page has no main thing, so the one filled button isn't missing here;
/// there is none at all. The rule protects the primary button's statement, and
/// where there is none, it protects nothing.
struct CardView<ContentBody: View>: View {
    @Environment(\.wide) private var wide
    @Environment(\.settingsWindow) private var settingsWindow
    @ViewBuilder var content: () -> ContentBody

    var body: some View {
        let corner = settingsWindow ? SwiftlyWindowMetric.groupRadius : Theme.cornerCard
        VStack(spacing: 0) { content() }
            // Card = 14, not 16: 16 belongs to surfaces of their own and the sheet
            // background, 14 to cards and groups. And `group` instead of `area`: a large
            // block carries the same tone lighter than a button; the reasoning is at the
            // token.
            .background(settingsWindow ? SwiftlyWindowMetric.group.color : Theme.groupsArea,
                        in: RoundedRectangle(cornerRadius: corner, style: .continuous))
            // A row's own fill (the iPad profile's chosen row, the press wash) follows the group's corners.
            .clipShape(RoundedRectangle(cornerRadius: corner, style: .continuous))
            .padding(.horizontal, settingsWindow ? SwiftlyWindowMetric.page : Theme.margin(wide: wide))
    }
}

/// **Normal case, not uppercase.**
///
/// It used to be 11 pt, in capitals, with +0.14 em tracking, the iOS 6 pattern
/// Apple hasn't used for years. In the TV app a group simply has "Automatic
/// Playback" above it: the same size as a row heading, in a muted tone, written
/// normally. Feedback with pictures from the TV app as direction.
///
/// The gain is not just fashion: uppercase is harder to read, needs tracking to
/// be legible at all, and VoiceOver spells it out depending on the word. And 11 pt
/// was the smallest size in the app, above a group whose rows carry 15; the
/// heading was quieter than what it heads.
struct GroupsTitle: View {
    let text: LocalizedStringKey
    /// The title as the core words it (already in the user's language); wins over `text`.
    var verbatim: String? = nil

    init(text: LocalizedStringKey) { self.text = text }

    init(verbatim: String) {
        self.text = ""
        self.verbatim = verbatim
    }

    var body: some View {
        // Same size and color as a section title on every other page: same role, same look.
        Group { if let verbatim { Text(verbatim: verbatim) } else { Text(text) } }
            .font(Theme.rail)
            .tracking(Theme.lockRail)
            .foregroundStyle(Theme.font)
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(.horizontal, Theme.edgeSpacing)
            // 10 instead of 8: the size grew from 11 to 20, and a spacing that suited an
            // 11 pt line sticks under a 20.
            .padding(.bottom, SwiftlyTokens.Spacing.sm)
    }
}

/// **The quiet line below a group or a page.**
///
/// It appeared three times almost identically: the version line in settings, the
/// same line in the profile, and the hint under the row list in the appearance
/// settings. Three places, one size, one color, each with its own note next to it
/// about why it is 12 and not 13.
///
/// **Scaling, not fixed**: it sits in settings, and those follow the
/// system font. Margin and spacing stay at the call site; one sits in a list, the
/// other in a stack.
struct Footer: View {
    let text: Text

    init(_ text: Text) { self.text = text }
    /// For fixed labels; `Text(verbatim:)` for everything that comes from the server
    /// or from the bundle.
    init(_ key: LocalizedStringKey) { self.text = Text(key) }

    var body: some View {
        text
            // 12 Regular is what the ladder says. There is no 13 Regular there; 13 is the
            // step below the poster and carries Medium.
            .growing(12)
            // White 30 percent would give 2.60:1, calculated, not estimated. For text 4.5:1
            // is the limit; `schriftSehrLeise` has 5.9:1.
            .foregroundStyle(Theme.fontVeryQuiet)
    }
}

/// The sides of a footer that stands under a group by itself: the page's margin, in the Mac's settings window the line of the
/// groups' headings.
private struct FooterSides: ViewModifier {
    @Environment(\.wide) private var wide
    #if os(iOS)
    @Environment(\.settingsWindow) private var settingsWindow
    #endif
    func body(content: Content) -> some View {
        #if os(iOS)
        content.padding(.horizontal, settingsWindow ? SwiftlyWindowMetric.page + SwiftlyWindowMetric.groupTitleInset : Theme.margin(wide: wide))
        #else
        content.padding(.horizontal, Theme.margin(wide: wide))
        #endif
    }
}
extension View {
    func footerSides() -> some View { modifier(FooterSides()) }
}

/// Hairline between rows, indented on the left as in the design.
struct SeparatorLine: View {
    var body: some View {
        Rectangle().fill(Theme.line).frame(height: 1)
            .padding(.leading, Theme.edgeSpacing)
    }
}

/// **The way back from every subpage: a round button, not a bare arrow.**
///
/// It used to appear three times almost identically, in `SubpageHeader`,
/// `DetailHeader` and `PagesArrow`, and once even with two different hit areas. An
/// arrow is also the same arrow three times.
///
/// **No disc.** It briefly had one, modeled on Apple's TV app. Feedback came the
/// same day: the back button as such a fat button isn't so nice, it was nicer
/// when it was just a small thing.
///
/// The point behind it holds generally: we don't have to copy everything Apple
/// does; we have our own design and stay with it. From the TV app come the colors
/// and the shape of the corners, not the furniture.
///
/// The building block stays anyway: it existed three times almost identically,
/// once even with two different hit areas. 20 pt icon, 44 as target.
extension SwiftlyBackButton {
    /// The app's chevron and its spoken label, in the glass circle on every page. Formerly glass only on the film and
    /// series pages. Swiftly Music keeps its bare arrow until its design is reviewed there.
    #if SWIFTLY_MUSIC
    init(surface: Surface = .bare, perform: @escaping () -> Void) {
        self.init(glyph: Image(icon: "chevron.left", size: 20), label: Text("Zurück"), surface: surface, perform: perform)
    }
    #else
    init(surface: Surface = .glass, perform: @escaping () -> Void) {
        self.init(glyph: Image(icon: "chevron.left", size: 20), label: Text("Zurück"), surface: surface, perform: perform)
    }
    #endif
    #if os(iOS)
    /// The same arrow for the iPad's and the Mac's top row, which draws the disc at 48 (`SwiftlyTopSearch`).
    init(topRow perform: @escaping () -> Void) {
        self.init(glyph: Image(icon: "chevron.left", size: SwiftlyTopRow.glyph(20)), label: Text("Zurück"), surface: .glass, perform: perform)
    }
    #endif
}

#if os(iOS)
extension SwiftlyTopBackRest {
    /// The app's chevron at rest, on a page with nothing behind it.
    init() { self.init(glyph: Image(icon: "chevron.left", size: SwiftlyTopRow.glyph(20))) }
}
#endif

/// **The close of a place sheet** (Profil, Merkliste on the phone): set on the sheet's stack, so every page in
/// it puts the one X at the right of its button row. `nil` everywhere else (tabs, title covers).
struct PlaceClose {
    let close: () -> Void
}

extension EnvironmentValues {
    @Entry var placeClose: PlaceClose? = nil
    /// The X stands over the top right of the profile's right column: a control in that column's title row keeps clear of it.
    @Entry var closeOverColumn = false
}

/// **The X of a place sheet**: the player's one X (`SwiftlyCloseButton`, the glass circle), in the 44 pt slot the back
/// arrow takes on the left, so both circles stand on the page margin like on the film and series pages.
/// **Pull to refresh, except in a place sheet** (Profil, Merkliste on the phone). There the pull down closes the sheet, as
/// in Profil. The page reloads by itself when it opens.
private struct PageRefreshable: ViewModifier {
    let action: @MainActor @Sendable () async -> Void
    @Environment(\.placeClose) private var placeClose
    func body(content: Content) -> some View {
        if placeClose == nil { content.swiftlyRefreshable(action) } else { content }
    }
}

extension View {
    func pageRefreshable(_ action: @escaping @MainActor @Sendable () async -> Void) -> some View {
        modifier(PageRefreshable(action: action))
    }
}

extension PlaceClose {
    /// The X of a page shown in place (sheet or cover): the shared `SwiftlyCloseButton` at control height.
    @MainActor var button: some View {
        SwiftlyCloseButton(label: Text("Schließen"), icon: { Image(icon: $0, size: $1) }, action: close)
            .accessibilityIdentifier("place.close")
            // Esc closes the sheet or cover with a hardware keyboard, as Apple's own apps do.
            .swiftlyEscapeLayer(close)
            .frame(width: SwiftlyTokens.Size.controlHeight, height: SwiftlyTokens.Size.controlHeight)
            .swiftlyFixedHeightType()
    }
}

/// Header of a subpage: arrow on the left, title left-aligned next to it. Not
/// Apple's centered title, no gray circle.
struct SubpageHeader<Right: View>: View {
    /// Carries the name of a library; it comes from the server and is therefore not
    /// translated.
    let title: String
    /// `nil` means: **this page is a root, not a path.**
    ///
    /// On iPad the watchlist is an area in the bar, and on iPhone a page that slides
    /// in from the right. The same header, two roles, and a back arrow on a root
    /// points nowhere.
    var back: (() -> Void)?
    /// **What stays free below the header.**
    ///
    /// Whoever puts a value row below passes 0 here and lets the spacing come from the stack.
    var bottom: CGFloat = 18
    /// The page keeps the pushed header (title in the pinned bar's place) although it has no arrow and no X: the sign-in's "Hallo"
    /// page. With `back == nil` the title would jump to the root look (large, at the left edge) in one frame (Prüfer #19).
    var holdsBackPlace = false
    @Environment(\.screenTopGap) private var screenTopGap
    /// The iPad in a window: iPadOS lays its own buttons over the top left corner, over the way back (F-456).
    @Environment(\.windowButtons) private var windowButtons
    /// How far the page behind has scrolled (the stacked title follows it); `nil`: this header stands above the scroll
    /// area. The header draws no veil: the frame lays the page's one top veil behind it (``PageTopVeil``).
    var scrolled: CGFloat?
    @ViewBuilder var right: () -> Right
    /// In a place sheet (Profil, Merkliste on the phone) a page one level deeper has one pinned row: arrow, small title in
    /// the middle, X (`PlaceClose`).
    @Environment(\.placeClose) private var placeClose
    /// In the profile's right column the X stands over this row's right end (`PadProfile`): the arrow on its line, the page's own
    /// control beside it.
    @Environment(\.closeOverColumn) private var closeOverColumn
    #if os(tvOS)
    /// Apple TV: Menu goes back, so no arrow; the title stands as on a root page, inside the safe area (top 60).
    private var pushed: Bool { false }
    #else
    private var pushed: Bool { back != nil || holdsBackPlace }
    #endif
    private var inPlace: Bool { placeClose != nil && pushed }
    @Environment(\.wide) private var pushedWide
    /// **Where the arrow stands on a pushed page: on the page margin of the width it is shown in**, the same place as the film
    /// and series pages' header (`DetailHeader`). It used the narrow margin everywhere, so on the iPad the arrow of a settings
    /// page stood 8 pt left of the detail page's (gate: detail vs settings-playback, 47 against 39 pt).
    private var pushedInset: CGFloat {
        #if os(iOS)
        Theme.margin(wide: pushedWide) - (SwiftlyTokens.Size.controlHeight - SwiftlyTokens.Size.playerGlass) / 2
        #else
        Theme.backInset
        #endif
    }
    #if os(tvOS)
    @Environment(\.wide) private var wide
    private var tvTop: CGFloat { Theme.edgeTop }
    private var tvBottom: CGFloat { 24 }
    /// The pages hang this header at minus the page margin; on the TV it brings that margin back itself.
    private var tvSide: CGFloat? { Theme.margin(wide: wide) }
    #else
    private var tvTop: CGFloat { 0 }
    private var tvBottom: CGFloat { 0 }
    private var tvSide: CGFloat? { nil }
    #endif

    /// The page header's pushed mode: the arrow, the title, the control at the right, the glass.
    ///
    /// **Eight, not twelve, and therefore without `BlurHeader`.** The same inset as in `PagesArrow`: with it the icon sits
    /// 30 pt from the edge, exactly where it stands on every other subpage, so the arrow does not jump between pages.
    var body: some View {
        #if os(iOS)
        if settingsWindow { SettingsWindowHeader(title: title, back: back, right: right) }
        else if pushedTopRow, let back { topRowHeader(back) } else { ownHeader }
        #else
        ownHeader
        #endif
    }

    #if os(iOS)
    @Environment(\.pushedTopRow) private var pushedTopRow
    @Environment(\.settingsWindow) private var settingsWindow
    /// A page beside the iPad's and the Mac's sidebar: the window's top row, under it the big title, which leaves with the finger, and
    /// the page's own control at the end of its line.
    private func topRowHeader(_ back: @escaping () -> Void) -> some View {
        let gone = SwiftlyTokens.Backdrop.headerCompactFrom
        return VStack(alignment: .leading, spacing: 0) {
            PageTop(back: back).zIndex(1)
            if !title.isEmpty {
                HStack(spacing: SwiftlyTokens.Spacing.md) {
                    SwiftlyHeaderTitle(Text(verbatim: title), style: .subpage)
                        .foregroundStyle(Theme.font)
                        .offset(y: -(scrolled ?? 0))
                        .opacity(1 - Double(min(max((scrolled ?? 0) / max(gone, 1), 0), 1)))
                    Spacer(minLength: 0)
                    right().swiftlyFixedHeightType()
                }
                .padding(.horizontal, Theme.margin(wide: true))
                .padding(.top, Theme.padTitleTop)
            }
        }
        .padding(.bottom, bottom)
    }
    #endif

    private var ownHeader: some View {
        SwiftlyPageHeader(.pushed, scrolled: scrolled ?? 0, glass: false,
                          stacked: pushed && !title.isEmpty && !inPlace, pinned: inPlace,
                          compact: title.isEmpty ? nil : SwiftlyHeaderCompact(Text(verbatim: title)),
                          leadingInset: tvSide ?? (!pushed ? Theme.rootHeaderInset : pushedInset), trailingInset: tvSide ?? (!pushed ? SwiftlyTokens.Spacing.md : pushedInset),
                          top: screenTopGap + (windowButtons && !inPlace && !closeOverColumn ? WindowButtons.height : 0)
                              + (inPlace ? Theme.placeSheetTop : 0) + (closeOverColumn && pushed ? Theme.placeHeaderTop(columns: true) : 0) + tvTop,
                          bottom: bottom + tvBottom) {
            #if os(tvOS)
            Text(verbatim: title).font(.app(size: TVSpec.detailTitle * 0.6, weight: .bold)).foregroundStyle(Theme.font).lineLimit(1)
            #else
            SwiftlyHeaderTitle(Text(verbatim: title), style: .subpage)
            #endif
        } lead: {
            // Without an arrow the title starts where it would otherwise stand; otherwise it would jump 44 pt to the
            // left on the root, and the page would look different from its neighbors.
            #if os(tvOS)
            Color.clear.frame(width: 0, height: 44)
            #else
            if let back { SwiftlyBackButton(perform: back) }
            else if holdsBackPlace { Color.clear.frame(width: 44, height: 44) }
            else { Color.clear.frame(width: 12, height: 44) }
            #endif
        } trail: {
            right()
            if inPlace, let placeClose { if holdsBackPlace { Color.clear.frame(width: SwiftlyTokens.Size.controlHeight, height: SwiftlyTokens.Size.controlHeight) } else { placeClose.button } }
            else if closeOverColumn, pushed { Color.clear.frame(width: SwiftlyTokens.Size.controlHeight, height: SwiftlyTokens.Size.controlHeight) }
        } below: {
            EmptyView()
        }
    }
}

extension SubpageHeader where Right == EmptyView {
    init(title: String, back: @escaping () -> Void) {
        self.init(title: title, back: back) { EmptyView() }
    }
}

extension View {
    /// **Content runs under the subpage title and fades there**, like on Profile, Home and
    /// the libraries. With the header stacked above the scroll area the page ended in a
    /// hard edge right below the title.
    func fadingUnderSubpageHeader(title: String, back: @escaping () -> Void) -> some View {
        modifier(FadingUnderSubpageHeader(title: title, back: back) { EmptyView() })
    }

    /// The same, with a control at the right edge of the header (Downloads: edit).
    func fadingUnderSubpageHeader<Right: View>(title: String, back: @escaping () -> Void,
                                               @ViewBuilder right: @escaping () -> Right) -> some View {
        modifier(FadingUnderSubpageHeader(title: title, back: back, right: right))
    }
}

/// **The top veil of every page**: the app's one top blur (`SwiftlyTopVeil`), placed by the page frames and by nothing
/// else. A frame lays it over its scroll content with `.overlay(alignment: .top)` *before* it adds its header as a
/// safe-area inset: so the veil hangs from the screen's top edge with the token's height, content runs under it, and the
/// header's rows stand on it. It used to be each header's own background: its place followed the header (lower under the
/// iPad's search row, twice on a subpage, with a plain tone on top on the iPad), which is how one page had the right veil
/// and the next one did not.
///
/// Its own view, so only it reads the scroll distance and a scroll step never rebuilds the page.
struct PageTopVeil: View {
    let distance: ScrollDistance
    @Environment(\.wide) private var wide
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    /// The scroll distance at which the wide layouts' veil comes.
    static let trigger: CGFloat = 2

    var body: some View {
        veil
            #if targetEnvironment(macCatalyst)
            // A click on the bar strip must not reach the card scrolled under it (a mouse has no touch-slop: the click
            // started the title behind; Pruefer Mac 97, a ghost tap). The veil itself takes no hits, so a strip does.
            .overlay(alignment: .top) {
                // From the window's very top: the title bar's strip (the safe-area inset) is part of it (Pruefer Mac 97, y < 28).
                Color.clear.frame(height: 92).contentShape(Rectangle()).onTapGesture {}
                    .ignoresSafeArea(edges: .top)
            }
            #endif
    }
}

extension PageTopVeil {
    /// **Wide (Mac, iPad): the veil comes at one point and fades in by time, shade and blur together, and fades out the
    /// same way on the way back**. The phone's veil follows the finger.
    @ViewBuilder fileprivate var veil: some View {
        if wide {
            let on = distance.value >= Self.trigger
            Color.clear.modifier(TimedTopVeil(strength: on ? 1 : 0))
                .animation(SwiftlyMotion.animation(.blurIn, reduceMotion: reduceMotion), value: on)
        } else {
            // top-veil: allow the wide/phone split of the frames' own reader (PageTopVeil), same part, same place
            SwiftlyTopVeil(scrolled: distance.value)
        }
    }
}

/// The top veil at a strength SwiftUI animates (each frame of the fade draws the veil at its own strength).
private struct TimedTopVeil: ViewModifier, Animatable {
    var strength: Double
    nonisolated var animatableData: Double {
        get { strength }
        set { strength = newValue }
    }
    // top-veil: allow the wide veil's timed strength, placed only by PageTopVeil
    func body(content: Content) -> some View { SwiftlyTopVeil(strength: strength, together: true) }
}

/// The modifier behind `fadingUnderSubpageHeader`. The scroll distance lives in an observed
/// object that only the header backdrop reads, so the page itself is never rebuilt.
private struct FadingUnderSubpageHeader<Right: View>: ViewModifier {
    let title: String
    let back: () -> Void
    @ViewBuilder var right: () -> Right
    @State private var distance = ScrollDistance()

    func body(content: Content) -> some View {
        content
            // Content runs under the header behind the same top veil as the tab pages (``PageTopVeil``): the
            // masked fade left a dark band of 4 cm where nothing showed through).
            .swiftlyTopEdgeIsOurs()
            // The Mac's settings window has a line of its own at the top; nothing runs under it.
            .overlay(alignment: .top) { if !settingsWindow { PageTopVeil(distance: distance) } }
            // The stacked header's big title follows the finger; past `stackedTravel` nothing changes any more.
            .onScrollGeometryChange(for: CGFloat.self) {
                min(max($0.contentOffset.y + $0.contentInsets.top, 0), SwiftlyHeaderTheme.stackedTravel)
            } action: { _, new in
                distance.value = new
            }
            .pointerCalm()
            .modifier(HeaderComesToRest(on: !padColumnRoot && !settingsWindow && placeClose == nil && !title.isEmpty))
            .safeAreaInset(edge: .top, spacing: 0) {
                if padColumnRoot {
                    // The iPad profile's right column: the page is chosen in the list beside it, so no way back; its title
                    // stands like "Konto" and "Profil" (element-18 „Wiedergabe“).
                    SwiftlyHeaderTitle(Text(verbatim: title), style: .large)
                        .frame(maxWidth: .infinity, alignment: .leading)
                        // The page's own control (Downloads: edit) as an overlay, so the title row keeps its height.
                        .overlay(alignment: .trailing) {
                            right().padding(.trailing, closeOverColumn ? SwiftlyTokens.Size.controlHeight + SwiftlyTokens.Spacing.md : 0)
                        }
                        .padding(.horizontal, Theme.margin(wide: true))
                        .padding(.top, Theme.headerTop)
                        .padding(.bottom, SwiftlyTokens.Spacing.md)
                } else {
                    ScrollingSubpageHeader(title: title, back: back, distance: distance, right: right)
                }
            }
            // Outside the header's inset: the veil's length follows the bar alone (none in a sheet), plus the top margin
            // the column's title keeps (see `SwiftlyTopVeilMeasure`).
            .swiftlyTopVeilMeasured(ownBar: padColumnRoot ? Theme.headerTop : pushedBar)
    }
    /// The window's top row stands above the title (iPad, Mac).
    private var pushedBar: CGFloat {
        #if os(iOS)
        pushedTopRow && !settingsWindow && !title.isEmpty ? Theme.topRowTop(gap: 0) + SwiftlyTopRow.height + Theme.padTitleTop : 0
        #else
        0
        #endif
    }
    #if os(iOS)
    @Environment(\.pushedTopRow) private var pushedTopRow
    #endif
    @Environment(\.settingsWindow) private var settingsWindow
    @Environment(\.padColumnRoot) private var padColumnRoot
    @Environment(\.placeClose) private var placeClose
    @Environment(\.closeOverColumn) private var closeOverColumn
}

/// **The big title of a stacked header never rests half behind the way back** (``HeaderRest``): a scroll that would end
/// there goes on or springs back. Touch only: a mouse wheel has no lift-off that could be led on, so the Mac keeps its own
/// stop. The page's insets stay as they are: room added here for short pages answered its own measurement, and the layout
/// of the guide with few channels never ended (F-350).
private struct HeaderComesToRest: ViewModifier {
    /// Off where the title does not travel: the iPad's right column and the pinned row of a place sheet.
    let on: Bool
    /// The path after which the small title has fully taken over (`SwiftlyPageHeader.compactOpacity`).
    nonisolated static let travel = SwiftlyTokens.Backdrop.headerCompactFrom + SwiftlyTokens.Backdrop.headerCompactSpan

    func body(content: Content) -> some View {
        #if os(iOS) && !targetEnvironment(macCatalyst)
        content
            .scrollTargetBehavior(Behavior(on: on))
        #else
        content
        #endif
    }

    private struct Behavior: ScrollTargetBehavior {
        let on: Bool
        func updateTarget(_ target: inout ScrollTarget, context: TargetContext) {
            guard on, context.axes.contains(.vertical) else { return }
            target.rect.origin.y = HeaderRest.offset(target: target.rect.minY, travel: HeaderComesToRest.travel)
        }
    }
}

/// ``HeaderComesToRest`` for a page that hangs its own header with a row under the title (collection, playlist).
struct SubpageTitleRest: ViewModifier {
    @Environment(\.placeClose) private var placeClose
    func body(content: Content) -> some View { content.modifier(HeaderComesToRest(on: placeClose == nil)) }
}

/// The subpage header that alone reads the scroll distance, so the page itself is never rebuilt.
struct ScrollingSubpageHeader<Right: View>: View {
    let title: String
    let back: () -> Void
    let distance: ScrollDistance
    /// What stays free below (``SubpageHeader/bottom``); a page with a row under its title passes 0.
    var bottom: CGFloat = 18
    @ViewBuilder var right: () -> Right

    var body: some View {
        SubpageHeader(title: title, back: back, bottom: bottom, scrolled: distance.value, right: right)
    }
}

/// Tab row with an accent line under the active entry.
struct PageTab: View {
    let title: [LocalizedStringKey]
    @Binding var selected: Int
    /// Optional verbatim label for the first tab (e.g. a season name from the server).
    var firstLabel: String? = nil
    /// Small chevron after the first tab's label; points up while `chevronOpen`.
    var firstChevron = false
    /// The chevron's width stays reserved (drawn invisible) while `firstChevron` is off: the season count is not known
    /// yet, the chevron stood from frame 1, and a one-season series takes it away without moving the tabs after it.
    var firstChevronReserved = false
    var chevronOpen = false
    /// Tabs that may still arrive (the series "Extras"): they take their width and gap in the row from frame 1, drawn
    /// invisible and not tappable until they are real, so the row never changes when they come.
    var hiddenTabs: Set<Int> = []
    /// Called when a tab is tapped that is already selected.
    var onReselect: ((Int) -> Void)? = nil
    /// The tab row sits on the same margin as the content below it (28 on iPad, 18 on iPhone).
    @Environment(\.wide) private var wide

    var body: some View {
        // **Every word keeps its own width from the first frame** (`lineLimit(1)` + `fixedSize`, the rule of the
        // desktop season tab): when the season picker arrives the first label grows ("Folgen" -> "Staffel 1"), and
        // the stack used to take the width from the other labels, which then wrapped ("Besetzun / g"). On a narrow
        // screen the gaps give way (28, 18, 10), never the words.
        #if os(iOS) && canImport(SwiftlyDesign)
        SwiftlyPageTabs(items: title.indices.map { $0 == 0 && firstLabel != nil ? Text(verbatim: firstLabel ?? "") : Text(title[$0]) },
                        selected: $selected, chevron: Image(icon: "chevron.down"),
                        chevronShown: firstChevron, chevronReserved: firstChevronReserved, chevronOpen: chevronOpen,
                        hidden: hiddenTabs, firstHint: Text("Staffel wählen"), onReselect: onReselect)
            .environment(\.swiftlyTypeface, .app)
            .padding(.horizontal, Theme.margin(wide: wide))
        #else
        legacyBody
        #endif
    }

    #if !(os(iOS) && canImport(SwiftlyDesign))
    private var legacyBody: some View {
        ViewThatFits(in: .horizontal) {
            tabs(gap: 28)
            tabs(gap: 18)
            tabs(gap: 10)
        }
        .padding(.horizontal, Theme.edgeSpacing)
        .overlay(alignment: .bottom) {
            Rectangle().fill(Theme.line).frame(height: 1)
        }
    }
    #endif

    private func tabs(gap: CGFloat) -> some View {
        HStack(spacing: gap) {
            ForEach(Array(title.enumerated()), id: \.offset) { pair in
                let active = pair.offset == selected
                Button {
                    if pair.offset == selected { onReselect?(pair.offset) }
                    else { withAnimation(Theme.toggle) { selected = pair.offset } }
                } label: {
                    HStack(spacing: SwiftlyTokens.Spacing.xs) {
                        if pair.offset == 0, let firstLabel {
                            Text(verbatim: firstLabel)
                        } else {
                            Text(pair.element)
                        }
                        if pair.offset == 0, firstChevron || firstChevronReserved {
                            Image(icon: "chevron.down")
                                .font(.system(size: SwiftlyTokens.TypeScale.labelIndex.size, weight: .semibold))
                                .rotationEffect(.degrees(chevronOpen ? 180 : 0))
                                .opacity(firstChevron ? 1 : 0)
                                .animation(Theme.motionReduced ? nil : SwiftlyMotion.toggle, value: firstChevron)
                                .accessibilityHidden(!firstChevron)
                        }
                    }
                        .lineLimit(1)
                        .fixedSize(horizontal: true, vertical: false)
                        // **One weight.** `active ? .semibold : .regular` in a horizontal row shifts the
                        // neighbors to its right when switching, since semibold is wider. Which tab is
                        // open is told by tone and line, and neither changes a width.
                        #if os(tvOS)
                        .font(.app(size: 34, weight: .medium))
                        #else
                        .font(Theme.listTitle)
                        #endif
                        .foregroundStyle(active ? Theme.font : Theme.fontQuiet)
                        .padding(.bottom, SwiftlyTokens.Spacing.md)
                        .overlay(alignment: .bottom) {
                            // **White, not accent.** The accent carries state, never ranking, and "this tab
                            // is selected" is ranking. The line stays: it shows *which* one, and weight alone
                            // cannot do that on three words.
                            Rectangle()
                                .fill(active ? Theme.font : .clear)
                                .frame(height: 2)
                        }
                        .padding(.top, SwiftlyTokens.Spacing.lg)
                        .contentShape(Rectangle())
                        .padding(.top, -15)
                }
                #if os(tvOS)
                .buttonStyle(SwiftlyTVTabStyle())
                #else
                .buttonStyle(Theme.PressButton())
                #endif
                .opacity(hiddenTabs.contains(pair.offset) ? 0 : 1)
                .allowsHitTesting(!hiddenTabs.contains(pair.offset))
                .accessibilityHidden(hiddenTabs.contains(pair.offset))
                // Which tab was open depended solely on the accent line and on the bold weight;
                // for VoiceOver all three were the same. Found on tvOS too: wherever a state
                // depends only on color, it is not spoken.
                .accessibilityAddTraits(active ? [.isButton, .isSelected] : .isButton)
                .accessibilityHint(pair.offset == 0 && firstChevron ? Text("Staffel wählen") : Text(verbatim: ""))
            }
            Spacer(minLength: 0)
        }
    }
}

/// Row in the file summary: label on the left, value on the right.
///
/// **No more `highlighted`.** The value was in accent, and the call site passed
/// it **unconditionally** for every audio track, so the accent was always on and
/// marked no state at all. A track name is a plain statement, and
/// the accent never carries a statement. For subtitles it depended on
/// `!subtitle.isEmpty`, i.e. on something the adjacent text already says.
/// The file-facts line: the label as a localized key or as the core words it.
extension SwiftlyFactRow {
    init(designation: LocalizedStringKey, value: String) { self.init(label: Text(designation), value: value) }
    init(verbatim label: String, value: String) { self.init(label: Text(verbatim: label), value: value) }
}

/// The one loading spinner of the app: system ring, small, in the text color.
extension View {
    /// A light selection tick whenever `trigger` changes (iPhone only).
    @ViewBuilder func selectionHaptic<T: Equatable>(_ trigger: T) -> some View {
        swiftlySelectionTick(trigger)
    }
}

/// Spinning ring for waiting times.
///
/// Own building block instead of ProgressView: the system ring brings its own
/// stroke width and its own gray and stands out next to the other blocks. Here
/// accent color and thickness determine the look.
#if !os(tvOS) // the TV has its own values for these names (Sources/tvOS/TVStyle.swift)
extension Theme {
    /// For everything that jumps: buttons like double tap.
    ///
    /// The motion itself is done by SF Symbols with '.bounce'. An own rotation angle
    /// was a mistake: it could only be added up, never taken back, and the buttons
    /// stayed crooked.
    /// Jump: the `leap` role (0.22 s spring). Under Reduce Motion a short fade instead of a jump, which
    /// is the point of the setting.
    static var leap: Animation {
        motionReduced ? fadeReduced : SwiftlyMotion.leap
    }
    /// Switching between two states, such as play and pause.
    ///
    /// The `toggle` role (0.15 s, damping 1, so it flips without overshoot); the other platforms fade linearly under Reduce Motion.
    static var toggle: Animation {
        motionReduced ? fadeReduced : SwiftlyMotion.toggle
    }
}
#endif

// MARK: - Navigation bar

/// The four areas at the bottom. Replaces the "Movies" and "Series" buttons that
/// used to be tiles on the home page.
enum Region: Int, CaseIterable, Identifiable {
    // **`downloads` comes last, although it is shown earlier.**
    //
    // The raw values are field indices: `MainView` keeps its page stacks as
    // `pfade[section.rawValue]`. If `downloads` were inserted between `seriesList` and
    // `search`, `search` would move from 3 to 4 and every stack would then sit under
    // the wrong area. Where it stands in the bar is determined by
    // ``sichtbare(downloads:)``, not by the order here.
    #if SWIFTLY_MUSIC
    // Swiftly Music has its own three places; the bar, its press feedback and the
    // selection plumbing below are the Player's, unchanged.
    case start, library, search
    #else
    // `requests` is the iPad's "Anfragen" place (sidebar only, while Seerr is connected); last, so no index moves.
    case start, movies, seriesList, search, downloads, watchlist, liveTv, requests
    #endif
    var id: Int { rawValue }

    /// The bar, in its order. **** without the setting the download space does not
    /// exist at all.
    ///
    /// Downloads sits left of search, and search stays at the far right: it is the
    /// only one you can hit with your thumb half asleep, and it has been there since
    /// the first version.
    ///
    /// **The watchlist exists only in the wide layout.** Narrow, it hangs on the icon
    /// at the top right, next to the profile; at the bottom there would be six tabs,
    /// and the space there belongs to the four places you switch between constantly.
    /// Wide, the icon group doesn't exist, it lives in the bar; there the watchlist is
    /// a row like Movies and Series. Before, it stood there as a `NavigationLink` at
    /// the bottom among the destinations and did **nothing**, because the sidebar lies
    /// outside the `NavigationStack` and a link without a stack points nowhere.
    ///
    /// Switched off in Appearance, the watchlist is not in the bar at all.
    static func visibleOnes(downloads: Bool, wide: Bool = false, watchlist: Bool = true,
                            liveTv: Bool = false, hidden: Set<Region> = []) -> [Region] {
        #if SWIFTLY_MUSIC
        return [.start, .library, .search].filter { !hidden.contains($0) }
        #else
        var list: [Region] = [.start, .movies, .seriesList]
        if wide, watchlist { list.append(.watchlist) }
        // With Live TV the narrow bar would hold six tabs: Downloads moves into the profile (a row there, the running
        // count on the profile picture) and the bar keeps five. Wide, the sidebar has room for both.
        if downloads, !(liveTv && !wide) { list.append(.downloads) }
        // Live TV stands before search, and only where the server has it.
        if liveTv { list.append(.liveTv) }
        list.append(.search)
        return list.filter { !hidden.contains($0) }
        #endif
    }

    var name: LocalizedStringKey {
        switch self {
        #if SWIFTLY_MUSIC
        case .start:     "Start"
        case .library:   "Bibliothek"
        case .search:    "Suche"
        #else
        case .start:     "Start"
        case .movies:     "Filme"
        case .seriesList:    "Serien"
        case .search:     "Suche"
        case .downloads: "Downloads"
        case .watchlist: "Merkliste"
        case .liveTv:    "Live TV"
        case .requests:  "Anfragen (Bereich)"
        #endif
        }
    }

    var symbol: String {
        switch self {
        #if SWIFTLY_MUSIC
        case .start:     "house"
        case .library:   "books.vertical"
        case .search:    "magnifyingglass"
        #else
        case .start:     "house"
        case .movies:     "film"
        case .seriesList:    "tv"
        case .search:     "magnifyingglass"
        // **The circle belongs to it.** A bare arrow between house, film, TV and
        // magnifier reads as a direction sign, not as a place.
        case .downloads: "arrow.down.circle"
        case .watchlist: "bookmark.fill"
        case .liveTv:    "play.tv"
        // Not the tray with a down arrow: beside "Downloads" it read as the same thing (Emil pass 1, #15).
        case .requests:  "sparkle.magnifyingglass"
        #endif
        }
    }

    /// Bottom-bar icon (`Sources/iOS/Icons.xcassets`, `tab-*`):
    /// outline when not selected, the filled variant when selected, as in Apple's tab bars.
    func tabAsset(selected: Bool) -> String? {
        let base: String
        switch self {
        #if SWIFTLY_MUSIC
        case .start:      base = "icon.tab-home"
        // No tab asset for the library yet (the icon step adds one): the bar falls back to the symbol.
        case .library:    return nil
        case .search:     base = "icon.tab-search"
        #else
        case .start:      base = "icon.tab-home"
        case .movies:     base = "icon.tab-movies"
        case .seriesList: base = "icon.tab-series"
        case .downloads:  base = "icon.tab-downloads"
        case .search:     base = "icon.tab-search"
        case .watchlist:  base = "icon.bookmark-simple"
        case .liveTv:     return nil   // no filled twin: the bar draws `symbol`
        case .requests:   return nil
        #endif
        }
        return selected ? base + ".fill" : base
    }
}

/// The app's side of one tab: the area's name and glyph in the state it shows (the outline at rest, the filled twin when
/// selected), and the running-downloads count on the Downloads tab. Drawing is the package's `SwiftlyTabBar`.
extension Region {
    func tabItem(active: Bool, running: Int = 0) -> SwiftlyTabItem<Region> {
        SwiftlyTabItem(id: self, title: Text(name),
                       glyph: tabAsset(selected: active).map { Image($0) } ?? Image(icon: symbol, size: 20),
                       iconOnlyGlyph: Image(icon: symbol, size: 25),
                       badge: running, badgeLabel: running > 0 ? Text("\(running) laden gerade") : nil)
    }
}

/// **The exit next to the search field** (Search tab, Live TV search): the quiet text button "Abbrechen". It clears the
/// page (word, keyboard, header back); the cross inside the field clears only the word - two glyphs, two scopes.
/// It comes last and goes first: on the same curve as the rest it lay over the fading profile picture.
struct SearchCloseEntry: View {
    let action: () -> Void
    var body: some View {
        // The Mac has Esc and the cross in the field: no iOS text button there (Pruefer Mac).
        if ProcessInfo.processInfo.isMacCatalystApp { EmptyView() } else { button }
    }
    private var button: some View {
        Button(action: action) { Text("Abbrechen") }
            .buttonStyle(.quietLink(accent: true))
            .fixedSize()
            .transition(.asymmetric(
                insertion: .opacity.animation(SwiftlyMotion.standard.delay(SwiftlyTokens.Motion.pressRowsDelay.response)),
                removal: .opacity.animation(SwiftlyMotion.quick)))
    }
}

extension Session {
    /// The name a person list shows: the user name, or the server's host when it is empty.
    var shownPerson: String { userName.isEmpty ? (serverURL.host() ?? "") : userName }
}

/// Where a tap on the area bar goes, or `nil` where there is none.
///
/// Via the environment and not as an argument: otherwise every root view would
/// have to pass the binding through, and the next one added would forget it.
private struct SectionSelectionKey: EnvironmentKey {
    static let defaultValue: Binding<Region>? = nil
}

/// Is this area the frontmost? Controls the pull-in on switching.
private struct SectionActiveKey: EnvironmentKey {
    static let defaultValue = true
}

/// Whether the downloads tab exists and how many are currently running.
///
/// **Via the environment for the same reason as ``bereichswahl``:** the bar is
/// created by three root views, and a fourth added later would forget to pass it
/// through. Both in one value because both concern the same bar and are always
/// set together.
///
/// **The count is read where it is drawn.** The root used to compute it from the whole list, so every change of a
/// download re-ran the root body and pushed a new value into all tab stacks. Now the value holds the list's owner and
/// `runningCount` counts inside the bar's own body.
struct DownloadBar: Equatable, @unchecked Sendable {
    var an = false
    /// Who owns the list (compared by identity) and how it counts what runs; read inside the drawing view's body.
    var owner: AnyObject?
    var running: (@MainActor () -> Int)?

    @MainActor var runningCount: Int { an ? running?() ?? 0 : 0 }

    static func == (a: DownloadBar, b: DownloadBar) -> Bool { a.an == b.an && a.owner === b.owner }
}

private struct DownloadBarKey: EnvironmentKey {
    static let defaultValue = DownloadBar()
}

/// **How often the already open tab was tapped again.**
///
/// A counter and not a switch: the page should react every time, not only the
/// first, and a switch would have to be reset by someone.
///
/// The path goes via ``bereichswahl``: the bar writes there even when nothing
/// changes, and ``MainView`` recognizes the second tap by that. Every other app
/// does it this way: the first tap takes you there, the second does something.
private struct TabStillTimesKey: EnvironmentKey {
    static let defaultValue = 0
}

extension EnvironmentValues {
    var sectionSelection: Binding<Region>? {
        get { self[SectionSelectionKey.self] }
        set { self[SectionSelectionKey.self] = newValue }
    }

    var sectionActive: Bool {
        get { self[SectionActiveKey.self] }
        set { self[SectionActiveKey.self] = newValue }
    }

    var downloadBar: DownloadBar {
        get { self[DownloadBarKey.self] }
        set { self[DownloadBarKey.self] = newValue }
    }

    var tabStillTimes: Int {
        get { self[TabStillTimesKey.self] }
        set { self[TabStillTimesKey.self] = newValue }
    }
}

extension View {
    /// Attaches the area bar at the bottom to this view.
    ///
    /// **It belongs in the root view, not above the page stack.** It used to hang
    /// there, and two errors followed that looked like two and were one:
    ///
    /// **When navigating to a subpage it vanished abruptly.** It depended on "is the
    /// path empty" and was detached while the new page was still sliding in from the
    /// right. In the root, the stack pushes the new page over it by itself; there is
    /// nothing to detach.
    /// - **A sheet lay underneath.** A sheet hangs in the page, the bar sat one level
    /// higher. The detour via a bottom inset only hid it; the attempt to lift the page
    /// stack above it covered the bar with an opaque background, so it was gone
    /// instead of dimmed.
    ///
    /// In the root the order is right by itself: content, bar, sheet. That is why this
    /// call comes **before** a page's sheets.
    #if !SWIFTLY_MUSIC
    /// - hidden: the page has no place for the bar (held sideways, a subpage of its own).
    /// - aside: the page's on-screen keyboard is up (Search): the bar steps aside but its band keeps swallowing touches
    /// until the keyboard covers it, see `SwiftlyTabBarMode.aside`.
    /// - miniAway: the page puts a bar of its own above the area bar (Downloads while editing): the mini player for another
    /// device leaves that place, the area bar stays.
    func sectionBar(hidden: Bool = false, aside: Bool = false, miniAway: Bool = false) -> some View {
        modifier(SectionBar(hidden: hidden, aside: aside, miniAway: miniAway))
    }
    #endif

    /// Pulls this content in a notch when switching areas.
    ///
    /// **Belongs on the scroll area, not on the page.** It sat on the whole page
    /// body, and that carries the header at the top: on Movies and Series title and
    /// profile picture moved along, on the home page they didn't, where it happened
    /// to lie in the right place already. Two pages, two behaviors, on top of that.
    ///
    /// The header is a bar like the bottom one: it stays fixed, and the content moves
    /// beneath it.
    func areaContent() -> some View {
        modifier(SectionContent(underStatus: nil))
    }

    /// Like ``bereichsinhalt()``, only with a layer of its own **between background
    /// and content**.
    ///
    /// The background behind the scroll area is opaque. Whoever wants to show
    /// something behind it cannot get there otherwise and puts it on top at the end,
    /// and then it lies over text and posters too. The layer belongs to the
    /// background: the content scrolls over it.
    func areaContent<U: View>(@ViewBuilder underStatus: () -> U) -> some View {
        modifier(SectionContent(underStatus: AnyView(underStatus())))
    }

    /// **Only the pull-in, without a background of its own.**
    ///
    /// `areaContent()` puts an opaque surface behind the content so nothing is
    /// revealed at the edges while pulling in. An empty state, however, lies **over**
    /// the scroll area and thus over its header; an opaque surface would hide the
    /// header.
    ///
    /// It doesn't need it either: it sits in the middle and leaves the background at
    /// the edges anyway. All it lacked was the motion, and that is why the downloads
    /// page was the one that jumped hard into view on opening while Home, Movies and
    /// Series pull in. Feedback: "nobody will notice, but I notice."
    func sectionWithPull() -> some View {
        modifier(SectionWithPull())
    }
}

private struct SectionWithPull: ViewModifier {
    @Environment(\.sectionActive) private var active

    func body(content: Content) -> some View {
        content
            // Anchor at the top, as in `SectionContent`: anchored at the bottom it visibly
            // came up from below while the pages next to it pull in from above. Feedback:
            // "animates in wrong, somehow from below, that doesn't fit."
            .scaleEffect(active ? 1 : Theme.sectionMetric, anchor: .top)
            .opacity(active ? 1 : 0)
            .animation(Theme.sectionSwitch, value: active)
    }
}

private struct SectionContent: ViewModifier {
    @Environment(\.sectionActive) private var active
    let underStatus: AnyView?

    func body(content: Content) -> some View {
        content
            // **Anchored at the top, not at the bottom.**
            //
            // Center won't work: then both edges move. So the question is only which one
            // should stand still, and for a while the answer was the wrong one.
            //
            // Anchored at the bottom, the lower edge stands still and the **upper** one
            // moves. But the header gradient lies there, and at the top it is practically
            // opaque at 0.98: during the 0.2 seconds the bare background gapes beneath it
            // where posters otherwise run through. On the device that is exactly what you
            // see. Feedback: "with the gradient at the top there is a black area for a few
            // ms instead of the gradient."
            //
            // Anchored at the top, the edge below the header stands still. The lower one
            // moves instead, and there it has no consequence because the nav bar lies above
            // it: 54 pt of opaque background behind which those few points disappear. The
            // edge once thought to be the visible one is the covered one.
            .scaleEffect(active ? 1 : Theme.sectionMetric, anchor: .top)
            // **A fixed background behind the moving content.**
            //
            // As it pulls in, it frees something at all the edges, and what shows up there
            // no longer belongs to it. This background is the same tone and does not move
            // along; so there is nothing to free there.
            .background {
                ZStack(alignment: .top) {
                    Theme.reason.ignoresSafeArea()
                    if let underStatus { underStatus }
                }
            }
            .animation(Theme.sectionSwitch, value: active)
    }
}

#if !SWIFTLY_MUSIC
// The Player's bar reads its own places' state (downloads, Live TV); Music draws its bar in MusicRoot.
private struct SectionBar: ViewModifier {
    /// A page held sideways (Live TV's guide grid) hides the bar, as the player does.
    var hidden = false
    /// The page's keyboard is up: the strip steps aside but keeps its band (`.aside`).
    var aside = false
    /// The page's own bar stands where the mini player for another device floats.
    var miniAway = false
    @Environment(\.wide) private var wide
    @Environment(\.statusColumn) private var statusColumn
    @Environment(\.sectionSelection) private var choice
    @Environment(\.downloadBar) private var downloads
    @Environment(\.liveTvShown) private var liveTvShown
    @Environment(\.hiddenRegions) private var hiddenRegions
    #if os(iOS)
    /// A deep page (`Subpage`) hides the bar through the frame's one switch.
    @Environment(\.overApp) private var overApp
    private var covered: Bool { overApp }
    #else
    private var covered: Bool { false }
    #endif

    #if os(iOS) && !SWIFTLY_MUSIC
    @Environment(TakeoverModel.self) private var takeover: TakeoverModel?
    /// The remote player grows out of the capsule and goes back into it (system zoom, as Swiftly Music's player).
    @Namespace private var remoteZoom
    @State private var remoteOpen: RemoteSession?
    /// The "elsewhere" capsule has finished coming in: from then on it lies above the bar (on its way in it is below).
    @State private var miniSettled = false
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    /// Something plays on another device and the bar stands at the bottom (not on Suche, whose field floats there).
    private var elsewhere: RemoteSession? {
        // Wide (iPad, Mac window) too: the sidebar has no bar to stand above, so the capsule floats at the bottom, centred.
        guard let choice, !(hidden || covered || aside || miniAway), choice.wrappedValue != .search else { return nil }
        return takeover?.offering
    }
    #endif

    #if os(iOS) && !SWIFTLY_MUSIC
    /// The click on the bar: the remote player opens out of it.
    private func openRemote(_ session: RemoteSession) { remoteOpen = session }
    #endif

    func body(content: Content) -> some View {
        content
        #if os(iOS) && !SWIFTLY_MUSIC
        .fullScreenCover(item: $remoteOpen) { session in
            if let model = takeover?.owner, let takeover {
                if SwiftlyMacZoom.runs {
                    // The Mac has no system zoom out of the bar. The cover's own way is the same as on the iPad:
                    // up from the bottom edge, and down again. The cross-fade of the
                    // title pages stood here for a day and read as a different app.
                    RemotePlayerScreen(model: model, takeover: takeover, sessionID: session.id, first: session,
                                       close: { remoteOpen = nil })
                } else {
                    RemotePlayerScreen(model: model, takeover: takeover, sessionID: session.id, first: session,
                                       close: { remoteOpen = nil })
                        .remoteZoomDestination(in: remoteZoom, reduceMotion: reduceMotion)
                }
            }
        }
        // The core names the sessions whose playback ended; the remote player of one of them goes back into the bar.
        .onChange(of: takeover?.endedCount) { _, _ in
            if let open = remoteOpen, takeover?.ended.contains(open.id) == true { remoteOpen = nil }
        }
        .environment(\.elsewhereMiniRoom, elsewhere == nil ? 0 : SwiftlyMiniTheme.height + SwiftlyMiniTheme.aboveBar)
        #if DEBUG
        // Proof hook: `-SwiftlyProofRemote open,esc,open,here` goes the remote player's way with no pointer or key on the
        // screen, one step every `-SwiftlyProofRemoteEvery` seconds (default 5) once the bar stands: `open` is the click on
        // the bar, `esc` what the Escape key's command does (`EscapeLayers.closeTop`), `here` the button "Hier weiterschauen".
        .task(id: elsewhere?.id) {
            let args = ProcessInfo.processInfo.arguments
            guard let elsewhere, !RemoteProof.ran, let at = args.firstIndex(of: "-SwiftlyProofRemote"), at + 1 < args.count else { return }
            RemoteProof.ran = true
            // With `SWIFTLY_PROOF_LAYER_SLOW=<n>` the window's layer animations run n times slower (the cover's way in and out).
            if let slow = ProcessInfo.processInfo.environment["SWIFTLY_PROOF_LAYER_SLOW"].flatMap(Float.init), slow > 0 {
                for case let scene as UIWindowScene in UIApplication.shared.connectedScenes {
                    for window in scene.windows { window.layer.speed = 1 / slow }
                }
            }
            let every = args.firstIndex(of: "-SwiftlyProofRemoteEvery").flatMap { args.indices.contains($0 + 1) ? Double(args[$0 + 1]) : nil } ?? 5
            for step in args[at + 1].split(separator: ",") {
                try? await Task.sleep(for: .seconds(every))
                switch step {
                case "open": openRemote(takeover?.offering ?? elsewhere)
                case "esc": NSLog("RemoteProof: esc closed a layer %d", EscapeLayers.shared.closeTop() ? 1 : 0)
                case "here": RemoteProof.here?()
                default: break
                }
                NSLog("RemoteProof: step %@ done, remote player open %d", String(step), remoteOpen == nil ? 0 : 1)
            }
            try? await Task.sleep(for: .seconds(every))
            NSLog("RemoteProof: end, remote player open %d, player open %d", remoteOpen == nil ? 0 : 1, (takeover?.owner?.playerOpen ?? false) ? 1 : 0)
        }
        #endif
        #endif
        .overlay(alignment: .bottom) {
            if let choice {
                // A wide layout, a page held sideways and a deep page all hide the bar: the mode `.hidden`.
                // The keyboard only moves it aside: the band stays a surface for the finger.
                let mode: SwiftlyTabBarMode = wide || statusColumn > 0 || hidden || covered ? .hidden : aside ? .aside : .bottom
                ZStack(alignment: .bottom) {
                    #if os(iOS) && !SWIFTLY_MUSIC
                    if let elsewhere, let takeover {
                        // Above the bar like Music's capsule: the page's side margin, 8 over the bar (Apple size, element 2).
                        ElsewhereMini(session: elsewhere, takeover: takeover, open: { openRemote(elsewhere) })
                            .remoteZoomSource(in: remoteZoom)
                            .frame(maxWidth: wide ? 560 : .infinity)
                            .frame(maxWidth: .infinity)
                            .padding(.horizontal, SwiftlyMiniTheme.side)
                            .padding(.bottom, wide || statusColumn > 0 ? SwiftlyMiniTheme.aboveBar + 12 : Theme.stripHeight + SwiftlyMiniTheme.aboveBar)
                            // Rises from the bar and fades in, and goes back down the same way.
                            .transition(reduceMotion ? .opacity : .move(edge: .bottom).combined(with: .opacity))
                            // On its way in the capsule comes out from behind the bar (below it); once it has arrived it rests above it.
                            .zIndex(miniSettled ? 1 : 0)
                            .task {
                                try? await Task.sleep(for: .milliseconds(500))
                                miniSettled = true
                            }
                            .onDisappear { miniSettled = false }
                    }
                    #endif
                    SwiftlyTabBar(mode,
                                  items: Region.visibleOnes(downloads: downloads.an, liveTv: liveTvShown, hidden: hiddenRegions).map {
                                      $0.tabItem(active: $0 == choice.wrappedValue,
                                                 running: $0 == .downloads ? downloads.runningCount : 0)
                                  },
                                  selected: choice.wrappedValue, look: .app, typeface: .app) { choice.wrappedValue = $0 }
                    #if os(iOS) && DEBUG
                    if TabStripProbe.log != nil { TabStripProbe(mode: mode).frame(width: 0, height: 0) }
                    #endif
                }
                // The capsule above the bar comes and goes with a spring; the bar itself keeps no animation of its own here.
                #if os(iOS)
                .animation(SwiftlyMotion.animation(.standard, reduceMotion: reduceMotion), value: elsewhere?.id)
                #endif
                // The cold start's tab bar comes in after the circle has led (`LaunchEntrance`); always there otherwise.
                #if !SWIFTLY_MUSIC
                .launchChromeTabs()
                #endif
            }
        }
    }
}
#endif

/// **The value row goes away when scrolling instead of scrolling along.**
///
/// "All" and "A-Z" sit under the page title and say how the list is currently
/// sorted. You want to know that **before** scrolling, not in the middle: whoever
/// is in the list has already decided. They stayed anyway because they sit in the
/// header, and took 44 points there permanently, which on an iPhone is half a tile
/// row. Feedback: "they don't need to be there anymore when you scroll down. That
/// would have solved many problems."
///
/// **Go away, not scroll away.** Scrolling along would mean pushing them under the
/// header, so two things run over each other, and the header would have to cover
/// them. Instead the row folds up in place: height and opacity go to zero
/// together, and the title above softly sinks to its final position. After that,
/// what stands at the top is exactly what stands at the top of every root page:
/// title, watchlist, profile.
///
/// **On the finger, not on a button press.** The value hangs directly on the
/// scroll offset, so the row opens and closes with the thumb and can be reversed
/// mid-motion. An animation of fixed duration would have a jump at the same spot.
///
/// The 44 are calculated: 30 pt pill height plus the 14 spacing above it, which
/// disappears with it. The row closes over exactly that distance, so it is gone
/// once you have scrolled as far as it was tall.
struct ValueRail<ContentBody: View>: View {
    /// How far it has scrolled. Zero at rest.
    let offset: CGFloat
    @ViewBuilder var content: () -> ContentBody

    /// Fully open at 1, fully closed at 0.
    private var opened: Double {
        1 - Double(min(max(offset / Theme.valueRailsDistance, 0), 1))
    }

    var body: some View {
        content()
            // **No more height change: it was an endless loop.**
            //
            // The row sat in the header, and the header is a safe-area inset of the scroll
            // area. If the inset changes its height, the inset changes; if the inset changes,
            // the area recomputes its geometry; that produces a new offset, which changes the
            // height. Scrolling down it runs through; scrolling up it tips over exactly at
            // the edge where the row opens again, and there the app stands still until the
            // system kills it. Feedback: "I scroll up again and always at the same spot,
            // bang, frozen frame."
            //
            // The row still fades out with scrolling; it no longer releases its space. That
            // is less than was planned, and it is what works without feedback. The space
            // would only be given back if the row moved into the scroll area instead of the
            // header; then it scrolls along, and that was exactly not wanted.
            // The pills are glass.
            .swiftlyFadeAsOne(opened)
            // Otherwise the pills stick out at the bottom while collapsing.
            .clipped()
            // Half collapsed, nothing sensible can be hit anymore, and a sheet that opens
            // from a vanishing row is a trap.
            .allowsHitTesting(opened > 0.5)
            .accessibilityHidden(opened < 0.5)
            .padding(.top, SwiftlyTokens.Spacing.md)
    }
}

/// The gradient at the top edge of scrollable pages: the token fade `blur.bar-top`.
struct HeaderHistory: View {
    var body: some View {
        // The token fade (`blur.bar-top`) from the screen's top edge.
        Color.clear
            .overlay(alignment: .top) {
                LinearGradient(stops: SwiftlyEdgeFade.gradientStops(.top, tone: Theme.reason), startPoint: .top, endPoint: .bottom)
                    .frame(height: SwiftlyEdgeFade.height(.top))
            }
            .ignoresSafeArea(edges: .top)
            .allowsHitTesting(false)
    }
}

/// Search field in the house style. No `.searchable`, which brings system height,
/// system gray and system corners.
struct SearchEntry: View {
    @Binding var text: String
    var placeholder: LocalizedStringKey = "Filme, Serien und Folgen"
    /// Controlled from outside so a Cancel button can dismiss the keyboard.
    @FocusState.Binding var atTap: Bool
    /// What the keyboard's search key triggers.
    var submit: (() -> Void)? = nil
    #if os(iOS) && canImport(SwiftlyDesign)
    /// The glass capsule of the phone's search (`.floating`) where the field stands over content, as in the iPad top row.
    var mode: SwiftlySearchField.Mode = .filled
    #endif

    var body: some View {
        #if os(iOS) && canImport(SwiftlyDesign)
        SwiftlySearchField(mode, text: $text, placeholder: Text(placeholder), clearLabel: Text("Eingabe löschen"),
                           icon: Image(icon: "magnifyingglass", size: 17),
                           clearIcon: Image(icon: "xmark.circle.fill", size: 17),
                           focused: $atTap, onSubmit: { submit?() })
            .environment(\.swiftlyTypeface, .app)
        #else
        legacyBody
        #endif
    }

    #if !(os(iOS) && canImport(SwiftlyDesign))
    private var legacyBody: some View {
        HStack(spacing: SwiftlyTokens.Spacing.sm) {
            Image(icon: "magnifyingglass", size: 17)
                .font(.app(size: 17))
                .foregroundStyle(Theme.font)

            TextField("", text: $text, prompt: Text(placeholder)
                .foregroundColor(Theme.fontVeryQuiet))
                // Search field: body text, so 15.
                .font(.app(size: 15))
                .foregroundStyle(Theme.font)
                .textInputAutocapitalization(.never)
                .autocorrectionDisabled()
                .submitLabel(.search)
                .focused($atTap)
                .onSubmit { submit?() }

            if !text.isEmpty {
                Button { text = "" } label: {
                    // **A filled circle again.** It once was one, became a bare cross ("with the four
                    // action circles the circle shape disappeared from the app"), and thereby stands
                    // as the only icon without a body in a field where everything else has a
                    // surface. Apple's search fields carry it filled without exception, from the home
                    // screen to the TV app, and that is not fashion: in a field currently holding
                    // text, a clear icon must be recognizable as a button and not as another
                    // character in the text.
                    Image(icon: "xmark.circle.fill", size: 17)
                        .font(.app(size: 17))
                        // Two tones: cross in `area`, disc in `schriftSehrLeise`, so the cross reads
                        // as a cut-out and not as a stroke on top.
                        .symbolRenderingMode(.palette)
                        .foregroundStyle(Theme.area, Theme.fontVeryQuiet)
                        // **The icon stays 17, the target becomes 44.** It was the smallest hit area in
                        // the app, less than half of Apple's minimum. Nothing changes visibly; the edge
                        // extends into the field's right inner padding, where nothing lies anyway.
                        .frame(width: 44, height: 44)
                        .contentShape(Rectangle())
                }
                // **Response to the finger.** `.plain` means no reaction: 44 pt hit area, and
                // visibly nothing happened on press. Apple starts the feedback on touch-down, not
                // on release.
                .buttonStyle(Theme.PressButton())
                .accessibilityLabel("Eingabe löschen")
                // Otherwise the 44 target would push the field apart.
                .padding(.trailing, -13)
            }
        }
        .padding(.horizontal, SwiftlyTokens.Spacing.md)
        // **48 like every other field.** It was the only one at 44. The same role, the same dimension: a field is a field,
        // and next to a 48 Cancel button it sat four points too flat.
        // `minHeight`, so the field may grow with a larger system font instead of
        // clipping the row.
        .frame(minHeight: Theme.controlHeight)
        // A search field is a filled capsule, not a drawn border: that is how it is on
        // the home screen, in the TV app and everywhere else. The border was the last
        // drawn edge in the app.
        .background(Theme.area, in: RoundedRectangle(cornerRadius: Theme.cornerField, style: .continuous))
    }
    #endif
}

/// Description that stands on three lines and expands on tap.
///
/// The full text was too heavy on the detail pages.
///
/// **Truncated or not is decided in the first layout pass, never after a measure.** The "Mehr" line used to
/// appear when two `onGeometryChange` heights had come back (a state change a frame or more later), and pushed
/// everything below it down by 34 pt. Now `CutLayout` measures the three-line cut and offers exactly that height to
/// a `ViewThatFits`: the plain text if it fits, else the cut text with its button. One pass, one answer.
struct CollapsibleText: View {
    @Environment(\.onImageTint) private var onImage
    let text: String
    @State private var opened = false

    private func body(_ lines: Int?) -> some View {
        Text(text)
            .growing(15)
            .lineSpacing(3)
            .foregroundStyle(Theme.font)
            .lineLimit(lines)
            .multilineTextAlignment(.leading)
            // Without this, a truncated text reports the width of the *whole* sentence as its
            // ideal size and the page jumps in width on expanding.
            .fixedSize(horizontal: false, vertical: true)
            // **`minWidth: 0`: never wider than the space.**
            .frame(minWidth: 0, maxWidth: .infinity, alignment: .leading)
    }

    private func toggle(_ title: LocalizedStringKey) -> some View {
        Button {
            withAnimation(Theme.leap) { opened.toggle() }
        } label: {
            Text(title)
                .font(Theme.tile)
                .foregroundStyle(Theme.accent)
                .frame(minHeight: 28, alignment: .leading)
                .contentShape(Rectangle())
        }
        // No surface over artwork color (experiment `experiment-glas`): the press shows
        // only in the text's opacity.
        .buttonStyle(SwiftlyWashPressStyle(onImage ? .dim : .wash))
        .accessibilityHint(opened ? "Zuklappen" : "Aufklappen")
    }

    var body: some View {
        CutLayout(opened: opened) {
            Group {
                if opened {
                    VStack(alignment: .leading, spacing: SwiftlyTokens.Spacing.xs) {
                        body(nil)
                        toggle("Weniger")
                    }
                } else {
                    ViewThatFits(in: .vertical) {
                        body(nil)
                        VStack(alignment: .leading, spacing: SwiftlyTokens.Spacing.xs) {
                            body(3)
                            toggle("Mehr")
                        }
                    }
                }
            }
            // The three-line cut, only to know its height.
            body(3)
                .hidden()
                .accessibilityHidden(true)
        }
        // VoiceOver reads the whole text anyway; the truncation is purely visual.
        .accessibilityElement(children: .contain)
    }
}

/// Child 0 is the content, child 1 the hidden three-line cut. The content gets the cut's height as its vertical
/// proposal (nothing when `opened`), which is what lets `ViewThatFits` choose between "whole text" and "cut + Mehr"
/// in the same pass.
private struct CutLayout: Layout {
    var opened: Bool

    private func cutHeight(_ subviews: Subviews, width: CGFloat?) -> CGFloat {
        subviews[1].sizeThatFits(ProposedViewSize(width: width, height: nil)).height
    }

    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        let width = proposal.width
        let cut = cutHeight(subviews, width: width)
        return subviews[0].sizeThatFits(ProposedViewSize(width: width, height: opened ? nil : cut))
    }

    func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        let cut = cutHeight(subviews, width: bounds.width)
        let box = ProposedViewSize(width: bounds.width, height: opened ? nil : cut)
        subviews[0].place(at: bounds.origin, anchor: .topLeading, proposal: box)
        subviews[1].place(at: bounds.origin, anchor: .topLeading, proposal: ProposedViewSize(width: bounds.width, height: nil))
    }
}

/// Hero image that grows on overscroll instead of slipping away.
///
/// The top edge stays attached to the top of the screen; only the bottom edge is
/// pulled down. On release it springs back.
///
/// **Not via the scroll offset in state:** it arrives one frame too late, and that
/// one frame was the hard edge that flashed at the top.
///
/// **And no longer with `GeometryReader`.** It rebuilt `Picture` on every frame of
/// scrolling, including the image-cache lookup, just to pass on one number.
/// `visualEffect` gets the same position in the same pass but computes only when
/// drawing: the image is scaled up from the bottom edge, which with `.fill` is
/// exactly what the taller frame height showed before.
struct HeroImage: View {
    let url: URL?
    /// `nil`: the full width (phone). The iPad title page's picture is narrower.
    var width: CGFloat? = nil
    var height: CGFloat = Theme.heroHeightValue
    var space: String = "blatt"
    /// The BlurHash of the head picture, painted until it is there.
    var blur: String? = nil
    /// The pictures the title's tiles showed (landscape first): frame 1 shows the first one the picture memory holds.
    var stand: [URL] = []
    /// The iPad title page: the picture runs out to the left and downward (inside the scaling, so it stretches with it).
    var soft = false

    var body: some View {
        Picture(url: url, width: width, height: height, corner: 0, blur: blur, stand: stand)
            .anchored(.top)
            .urgent()
            .modifier(SoftEdge(on: soft))
            // Stretch on overscroll and half-speed parallax: the design package's one part (the iPad's soft picture keeps only the stretch).
            .swiftlyHeroParallax(height: height, in: space, parallax: !soft)
    }
}

private struct SoftEdge: ViewModifier {
    let on: Bool
    @ViewBuilder func body(content: Content) -> some View {
        if on { content.modifier(HeroSoftEdge()) } else { content }
    }
}

/// The picture's soft edge on the wide title page (iPad, Mac): it runs out into the page's colour **around its top right
/// corner**, in one elliptical fall-off instead of a ramp to the left and one downward.
///
/// Two straight ramps multiply to a rectangle: every line of equal opacity is an L with a vertical and a horizontal
/// stretch, and a very bright picture on the dark page showed exactly those. Around the corner the lines of equal opacity are quarter ellipses: no stretch
/// of the run-out is parallel to an edge of the window, and the picture's left and lower edge are fully clear.
private struct HeroSoftEdge: ViewModifier {
    func body(content: Content) -> some View {
        content.mask {
            EllipticalGradient(stops: Self.stops, center: .topTrailing, startRadiusFraction: 0, endRadiusFraction: 1)
        }
    }

    /// Share of the way from the corner to the picture's far edges that stays fully drawn.
    private static let core: CGFloat = 0.4

    /// The fall-off on a smootherstep curve (no kink where it starts or ends) in fine steps: a straight ramp shows a line
    /// at both ends.
    private static let stops: [Gradient.Stop] = (0...16).map { i in
        let t = CGFloat(i) / 16
        let s = t * t * t * (t * (t * 6 - 15) + 10)
        return .init(color: .black.opacity(1 - s), location: core + (1 - core) * t)
    }
}

/// How many titles are in this library.
///
/// **A statement, not an action**, so quiet text and no box. Plex sets it as a
/// filled capsule; there it is a button. It answers "am I through here?", and
/// without it you scroll into uncertainty.
struct CountMark: View {
    /// `nil` while the number is still unknown: the slot stays reserved (hidden, typical width) so the chips beside it do not move.
    let count: Int?

    init(count: Int?) { self.count = count }

    var body: some View {
        // Never squeezed or wrapped by the chips beside it; the larger gap keeps "100.000" from reading like a chip.
        #if os(tvOS)
        // On the TV the word stands with the number: "7 Titel".
        Text("\((count ?? 0)) Titel")
            .font(.app(size: 26, weight: .medium))
            .foregroundStyle(Theme.fontQuiet)
            .lineLimit(1)
            .fixedSize()
            .layoutPriority(1)
            .padding(.leading, SwiftlyTokens.Spacing.xs)
            .opacity(count == nil ? 0 : 1)
            .accessibilityHidden(count == nil)
        #else
        SwiftlyChipCount(count ?? 0, label: Text("\((count ?? 0)) Titel"))
            .lineLimit(1)
            .fixedSize()
            .layoutPriority(1)
            .padding(.leading, SwiftlyTokens.Spacing.xs)
            .opacity(count == nil ? 0 : 1)
            .accessibilityHidden(count == nil)
            .swiftlyAnimation(SwiftlyMotion.quick, value: count)
        #endif
    }
}

// MARK: - Input field

extension SwiftlyField {
    /// The app's field: the app's icon set and wording, its typeface, and (for a secret field) the privacy cover that keeps
    /// the app switcher's image free of the sign-in form.
    ///
    /// `symbol` empty means a field without a leading icon (the header rows). `placeholder` is a key, not a string:
    /// otherwise it stays in the source language while the page around it is translated.
    @MainActor
    static func app(text: Binding<String>, symbol: String, placeholder: LocalizedStringKey = "", secret: Bool = false,
                    reveal: Bool = true, address: Bool = false, kind: Kind = .plain,
                    onSubmit: @escaping () -> Void = {}) -> some View {
        SwiftlyField(text: text,
                     icon: symbol.isEmpty ? nil : Image(icon: symbol, size: 17),
                     placeholder: Text(placeholder), secret: secret, reveal: reveal,
                     eye: Image(icon: "eye", size: 17), eyeOff: Image(icon: "eye.slash", size: 17),
                     showLabel: Text("Passwort zeigen"), hideLabel: Text("Passwort verbergen"),
                     kind: kind, address: address, onSubmit: onSubmit)
            .environment(\.swiftlyTypeface, .app)
            #if os(iOS)
            .background { if secret { VisibilityProtectionAnchor().frame(width: 0, height: 0) } }
            #endif
    }
}

#if os(iOS)
/// **Privacy screen for the secret field.** When the scene loses the foreground
/// (app switcher, home, Control Center), a dark blur lies over the window before
/// iOS takes the image for the switcher; with "show password" the password would
/// otherwise be in it in plain text. It disappears again on returning to the
/// foreground. Attached only while the field is mounted; the counterpart on
/// Android: `VisibilityProtection` with `FLAG_SECURE`.
private struct VisibilityProtectionAnchor: UIViewRepresentable {
    func makeUIView(context: Context) -> AnchorView { AnchorView() }
    func updateUIView(_ uiView: AnchorView, context: Context) {}

    final class AnchorView: UIView {
        private var cover: UIView?
        private var observer: [NSObjectProtocol] = []

        /// Also unregistering the observers: when the field leaves the window, this call
        /// comes with `window == nil`.
        override func didMoveToWindow() {
            super.didMoveToWindow()
            observer.forEach(NotificationCenter.default.removeObserver)
            observer = []
            distance()
            guard let scene = window?.windowScene else { return }
            let nc = NotificationCenter.default
            observer = [
                nc.addObserver(forName: UIScene.willDeactivateNotification, object: scene,
                               queue: .main) { [weak self] _ in
                    MainActor.assumeIsolated { self?.covers() }
                },
                nc.addObserver(forName: UIScene.didActivateNotification, object: scene,
                               queue: .main) { [weak self] _ in
                    MainActor.assumeIsolated { self?.distance() }
                },
            ]
        }

        private func covers() {
            guard cover == nil, let window = window else { return }
            // glass-check: allow the privacy cover in the app switcher, not a glass surface.
            let d = UIVisualEffectView(effect: UIBlurEffect(style: .systemThickMaterialDark))
            d.frame = window.bounds
            d.autoresizingMask = [.flexibleWidth, .flexibleHeight]
            window.addSubview(d)
            cover = d
        }

        private func distance() {
            cover?.removeFromSuperview()
            cover = nil
        }
    }
}
#endif

// MARK: - Placeholders instead of a spinner

/// A poster with two text lines below it, all as placeholders.
struct ArtworkPlaceholder: View {
    var body: some View {
        VStack(alignment: .leading, spacing: SwiftlyTokens.Spacing.sm) {
            SwiftlySkeleton()
                .aspectRatio(2.0 / 3.0, contentMode: .fit)
            // The real tile's caption: title line, caption gap, quiet line, at the tokens' line heights.
            VStack(alignment: .leading, spacing: SwiftlyTileTheme.captionGap) {
                SwiftlySkeleton(corner: 3).frame(height: SwiftlyTokens.TypeScale.labelTile.lineHeight)
                SwiftlySkeleton(corner: 3).frame(width: 42, height: SwiftlyTokens.TypeScale.captionSmall.lineHeight)
            }
        }
    }
}

/// A grid of poster placeholders, as wide as the real one.
struct GridPlaceholder: View {
    let columns: Int
    /// How many rows. Two are enough: nobody sees more before the answer arrives, and
    /// every additional one is work for nothing.
    var rails: Int = 3

    var body: some View {
        LazyVGrid(columns: Array(repeating: GridItem(.flexible(), spacing: Theme.tileSpacing),
                                 count: columns),
                  alignment: .leading, spacing: Theme.gridRowGap) {
            ForEach(0 ..< (columns * rails), id: \.self) { _ in
                ArtworkPlaceholder()
            }
        }
        .accessibilityElement(children: .ignore)
        .accessibilityLabel("Lädt")
    }
}

/// A row of poster placeholders, for the home page.
struct RailsPlaceholder: View {
    @Environment(\.wide) private var wide
    var landscape = false

    var body: some View {
        VStack(alignment: .leading, spacing: SwiftlyTokens.Spacing.md) {
            // Same 24 pt line the real title (20 pt) occupies at the top of the row, bar centered in it.
            SwiftlySkeleton(corner: 4)
                .frame(width: 148, height: 18)
                .frame(height: 24)
                .padding(.horizontal, Theme.margin(wide: wide))
            // **As an overlay, not as content.** Four tiles side by side are about 1000
            // points wide, and that is how wide the whole home page including the bar became
            // while the placeholders stood (measured in the simulator: page 440, home 1016).
            // A frame with `maxWidth` doesn't help because the scroll area asks for the ideal
            // width. The overlay contributes nothing to the size; the row is as wide as there
            // is room and clips.
            Color.clear
                .frame(height: landscape ? Theme.railsLandscapeHeight(wide: wide)
                                    : Theme.railsHeight(wide: wide))
                .overlay(alignment: .leading) {
                    HStack(spacing: Theme.tileSpacing) {
                        ForEach(0 ..< 4, id: \.self) { _ in
                            SwiftlySkeleton()
                                .frame(width: landscape ? Theme.railsLandscapeWidth(wide: wide)
                                                   : Theme.railsWidth(wide: wide),
                                       height: landscape ? Theme.railsLandscapeHeight(wide: wide)
                                                    : Theme.railsHeight(wide: wide))
                        }
                    }
                    .padding(.horizontal, Theme.margin(wide: wide))
                }
                .clipped()
        }
        // The full height of a real row (`Theme.railBlockHeight`), top-aligned like `Rail`.
        .frame(height: Theme.railBlockHeight(landscape: landscape, wide: wide), alignment: .top)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel("Lädt")
    }
}

extension View {
    /// **Running content stops at `size.read-width` on the wide layout.**
    ///
    /// Text, the main button and episode rows are for reading; stretched over an iPad's
    /// full width they become lines of 140 characters. `inset` is the horizontal padding
    /// that sits inside the frame (episode rows carry their own), so the text itself still
    /// gets the token width. Narrow layouts are not touched.
    func readColumn(wide: Bool, inset: CGFloat = 0) -> some View {
        frame(maxWidth: wide ? Theme.readWidth + 2 * inset : .infinity, alignment: .leading)
    }

    /// The title page's text column: on the iPad `size.form-width` (420), on the phone the full width.
    func titleColumn(wide: Bool) -> some View {
        frame(maxWidth: wide && SwiftlyDevice.current == .pad ? Theme.formWidth : .infinity, alignment: .leading)
    }

    /// The title page's play button and action row as one block: the phone's width on the phone, the share of the reading
    /// column the design gives the play button from regular width on (the row's four fields then sit as on the phone).
    func titleActionBlock(wide: Bool) -> some View {
        frame(maxWidth: wide ? Theme.readWidth * SwiftlyPartsTheme.wideButtonShare : .infinity, alignment: .leading)
    }
}

// MARK: - iPad: the top row of every root page

private struct OpenProfileKey: EnvironmentKey { nonisolated(unsafe) static var defaultValue: (() -> Void)? = nil }
extension EnvironmentValues {
    /// What the avatar in the iPad's top row does (opens the profile); set once by `MainView`, `nil` elsewhere.
    var openProfile: (() -> Void)? {
        get { self[OpenProfileKey.self] }
        set { self[OpenProfileKey.self] = newValue }
    }
}

extension EnvironmentValues {
    /// How much room the mini player for another device takes above the tab bar (0 without one): root pages add it to
    /// their bottom margin so the last row is not hidden under it.
    @Entry var elsewhereMiniRoom: CGFloat = 0
}

extension View {
    /// **The pager's dots, for VoiceOver**: one adjustable element ("Server 2 von 3"; swipe up or down to move), instead of
    /// being hidden. A swipe-only pager told nobody that more servers exist (Funde 2, #12).
    func pagerDotsAccessibility(ids: [String], page: Binding<String>) -> some View {
        let index = ids.firstIndex(of: page.wrappedValue) ?? 0
        return accessibilityElement(children: .ignore)
            .accessibilityLabel(Text("Server \(index + 1) von \(ids.count)"))
            .accessibilityAdjustableAction { direction in
                switch direction {
                case .increment: if index + 1 < ids.count { page.wrappedValue = ids[index + 1] }
                case .decrement: if index > 0 { page.wrappedValue = ids[index - 1] }
                @unknown default: break
                }
            }
    }
}

#if DEBUG && os(iOS) && !SWIFTLY_MUSIC
/// State of the proof run `-SwiftlyProofRemote` (see the tab bar's modifier).
@MainActor enum RemoteProof {
    static var ran = false
    /// The remote player's "Hier weiterschauen", set while it is on screen.
    static var here: (() -> Void)?
}
#endif


