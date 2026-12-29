import SwiftUI

/// Values the design has no token for yet. Each one waits for a design token; when the token exists,
/// the line here is replaced by it and this entry is deleted.
public enum SwiftlyPending {
    /// Player edge swipe (brightness left, volume right): the zone's width, its gap to the screen edge (the system's back swipe
    /// lives there), the room kept free above (title bar) and below (scrubber), the level line's width, how long it stays after
    /// release (wish: `size.player-edge-*`, `motion.player-edge-hold` 0.5 s).
    public static let edgeZone = CGFloat(72)
    public static let edgeInset = CGFloat(24)
    public static let edgeClearTop = CGFloat(110)
    public static let edgeClearBottom = CGFloat(170)
    public static let edgeLineWidth = CGFloat(3)
    public static let edgeLineHold = 0.5
    /// The player's scrubber under a finger: 8 pt instead of 4, no handle (reason: same as the music volume slider; wish: `size.track-touched` 8).
    public static let trackTouched = CGFloat(8)
    /// Largest system text size a fixed-height part follows (tab bar, header bars, tiles and their captions, rails, chips,
    /// the player). Text that flows (descriptions, rows, sheets, page titles) follows the system up to AX5 (wish:
    /// `type.cap-fixed-height`).
    public static let typeCapFixedHeight = DynamicTypeSize.accessibility1
    /// "Wer schaut?" (stage): how far the picked picture settles toward the centre before the page behind comes up
    /// (wish: `motion.pick-settle-travel` 16).
    public static let pickSettleTravel = CGFloat(16)
    /// Header buttons on a glass disc: how far the back chevron stands left of its disc's middle. 0: the glyph's own middle is the disc's (measured; wish: `size.chevron-optical` 0).
    public static let chevronOptical = CGFloat(0)
    /// The Mac under the pointer and under a click, as a change of brightness (wish: `state.mac-hover`, `state.mac-press`).
    public static let macHovered = 0.05
    public static let macPressed = -0.08
    /// Header share on a glass disc: the glyph moves this far up so it looks centred (reason: the open box under the arrow carries the weight; wish: `size.share-optical`).
    public static let shareOptical = CGFloat(1.5)
    /// Video player head: the gap between the title and its small line under it, one block like the Apple TV app (reason: the 4 pt gap plus the centred 26 pt row read as a big hole; wish: `space.player-title-gap` 2).
    public static let playerTitleGap = CGFloat(2)
    /// "Wer schaut?" (stage): the picker's fade waits this long after the press so the picked picture leads and the page
    /// follows; the session switch itself starts at once (wish: `motion.pick-fade-delay` 0.1 s).
    public static let pickFadeDelay = 0.1
    /// Cold start: the veils (header, tab bar, "Wer schaut?" backdrop) wait for the first content frame; if it never comes
    /// they open on their own after this many seconds (wish: `motion.veil-failsafe` 2).
    public static let veilFailsafe = 2.0
    /// Held veils draw at this share (practically clear) so the blur's first, slow draw happens under the plain ground
    /// (wish: `blur.warm-strength` 0.001).
    public static let veilWarm = 0.001
}

// Motion: the ease-out bezier of the design's `curve.ease-out` (the app's generated `Curves.easeOut*`), which the package
// tokens do not carry yet; the Reduce Motion fade uses it.
extension SwiftlyPending {
    /// Control points of the ease-out curve (wish: `curve.ease-out` in the package tokens).
    public static let curveEaseOut = (x1: 0.23, y1: 1.0, x2: 0.32, y2: 1.0)
    /// The design's `curve.ease-in-out` (moving on screen, a cross-fade between whole pages).
    public static let curveEaseInOut = (x1: 0.77, y1: 0.0, x2: 0.175, y2: 1.0)
}

// Shared title pages (Start, film, series, search): values the pages drew raw.
extension SwiftlyPending {
    /// The profile picture in the Start header and the account switch (34, between `size.avatar` 32 and the 44 control)
    /// (wish: `size.avatar-header` 34).
    public static let avatarHeader = CGFloat(34)
    /// A one-point rule between fact rows and under titles (wish: `size.hairline` 1).
    public static let hairline = CGFloat(1)
    /// Skeleton of a person tile on the series page: the round picture (wish: `size.skeleton-person` 76, corner half).
    public static let skeletonPerson = CGFloat(76)
    /// Skeleton of a person tile: the name bar's width (wish: `size.skeleton-person-name` 60).
    public static let skeletonPersonName = CGFloat(60)
    /// A person tile's width on the series page, and the grid's widest tile (wish: `size.person-tile` 84 / 110).
    public static let personTile = CGFloat(84)
    public static let personTileMax = CGFloat(110)
    /// Skeleton of a text block: the corner of a line bar (wish: `radius.skeleton-text` 4) and how much shorter the last
    /// line stands (wish: `size.skeleton-last-line-short` 120).
    public static let skeletonTextCorner = CGFloat(4)
    public static let skeletonLastLineShort = CGFloat(120)
    /// Skeleton of "Gesehen von": the round picture (wish: `size.skeleton-watcher` 60).
    public static let skeletonWatcher = CGFloat(60)
    /// Corner of the thin progress bar under a title (wish: `radius.progress-bar` 2).
    public static let progressBarCorner = CGFloat(2)
    /// Drop-down panel of the season picker: the checkmark column (18, as in the selection sheet) and the narrowest panel
    /// (wish: `size.menu-check-column` 18, `size.menu-min-width` 180).
    public static let menuCheckColumn = CGFloat(18)
    public static let menuMinWidth = CGFloat(180)
    /// Glyph of an empty state (search before the first word), the size `Leerzustand` sets (wish: `icon.empty-state` 44).
    public static let emptyGlyph = CGFloat(44)
    /// Least height of an action row in the hero menu; a minimum, so larger type is never cut (wish: `size.action-row-min` 50).
    public static let actionRowMin = CGFloat(50)
    /// Episodes/chapters box in the player: the tab strip's height, the tab label's height and the still's size
    /// (wish: `size.box-tabs` 46, `size.box-tab-label` 26, `size.box-still` 100 x 56).
    public static let boxTabs = CGFloat(46)
    public static let boxTabLabel = CGFloat(26)
    public static let boxStill = CGSize(width: 100, height: 56)
    /// Tech badge on the TV: the gap between its lines, read from three metres (wish: `space.tech-badge-tv` 7).
    public static let techBadgeGapTV = CGFloat(7)
    /// Meta line of a title (year, runtime, genre; the detail under a row title): 12, below `caption` 13 on no scale step yet
    /// (wish: `type.meta-line` 12).
    public static let metaLine = CGFloat(12)
    /// Room between the lines of a description paragraph (wish: `type.paragraph-gap` 3).
    public static let paragraphGap = CGFloat(3)
    /// Detail header: the small title comes this many points before the hero picture's end (`size.hero-height` - 150) and is
    /// fully there 40 points later (wish: `motion.detail-title-handover` 150, `motion.detail-title-ramp` 40).
    public static let detailTitleHandover = CGFloat(150)
    public static let detailTitleRamp = CGFloat(40)
}

// iPhone player chrome: the numbers the big player, its layers and its sheets still typed by hand.
extension SwiftlyPending {
    /// A blur layer is drawn this far past the screen so its edge never flashes bright when it fades in (wish: `blur.overdraw`).
    public static let blurOverdraw = CGFloat(60)
    /// Dark veil over the running picture while the controls or a layer stand on it (wish: `color.scrim-picture`).
    public static let scrimPicture = ColorToken(light: SwiftlyTokens.Colors.surfaceOverlay.light, dark: SwiftlyTokens.Colors.surfaceOverlay.dark, alpha: 0.45)
    /// Ground of a notice that floats on the picture ("Gesperrt", a hint) (wish: `color.scrim-notice`).
    public static let scrimNotice = ColorToken(light: SwiftlyTokens.Colors.surfaceOverlay.light, dark: SwiftlyTokens.Colors.surfaceOverlay.dark, alpha: 0.7)
    /// Top band of the controls' veil, held flat until the button row ends (wish: `color.scrim-band-top`).
    public static let scrimBandTop = ColorToken(light: SwiftlyTokens.Colors.surfaceOverlay.light, dark: SwiftlyTokens.Colors.surfaceOverlay.dark, alpha: 0.55)
    /// Bottom band of the controls' veil at its knee and at the edge, densest where the time row sits (wish: `color.scrim-band-bottom`).
    public static let scrimBandBottomKnee = ColorToken(light: SwiftlyTokens.Colors.surfaceOverlay.light, dark: SwiftlyTokens.Colors.surfaceOverlay.dark, alpha: 0.42)
    public static let scrimBandBottom = ColorToken(light: SwiftlyTokens.Colors.surfaceOverlay.light, dark: SwiftlyTokens.Colors.surfaceOverlay.dark, alpha: 0.62)
    /// Where the top band stops being flat and where the bottom band's knee sits, as a share of the band (wish: `scrim.band-hold`).
    public static let scrimBandHold = 0.45
    public static let scrimBandKnee = 0.55
    /// A chosen language chip on the picture ground (wish: `color.chip-selected-on-picture`).
    public static let chipSelectedOnPicture = ColorToken(light: SwiftlyTokens.Colors.surfaceSelected.light, dark: SwiftlyTokens.Colors.surfaceSelected.dark, alpha: 0.24)
    /// The chosen part and the pointer's light on the mini player's glass (wish: `color.glass-mini-chosen`, `color.glass-mini-hover`).
    public static let miniGlassChosen = ColorToken(light: SwiftlyTokens.Colors.baseWhite.light, dark: SwiftlyTokens.Colors.baseWhite.dark, alpha: 0.09)
    public static let miniGlassHover = ColorToken(light: SwiftlyTokens.Colors.baseWhite.light, dark: SwiftlyTokens.Colors.baseWhite.dark, alpha: 0.05)
    /// A layer's choice column: narrow for the short choices, on iPhone and iPad (wish: `size.layer-column`).
    public static let layerColumn = CGFloat(210)
    public static let layerColumnPad = CGFloat(260)
    /// Gap between a layer's columns, iPad and landscape iPhone; portrait takes `Spacing.lg` (wish: `spacing.layer-column-gap`).
    public static let layerColumnGap = CGFloat(40)
    public static let layerColumnGapPad = CGFloat(56)
    /// The columns start this far under the X row so no heading runs past it (wish: `spacing.layer-columns-drop`).
    public static let layerColumnsDrop = CGFloat(6)
    /// Height of the episode/chapter panel's tab row and the thin line under the chosen tab (wish: `size.panel-tabs`).
    public static let panelTabsHeight = CGFloat(46)
    public static let panelTabLine = CGFloat(2)
    /// A still (chapter or episode) in the panel's rows, 16:9 (wish: `size.panel-still`).
    public static let panelStillWidth = CGFloat(100)
    public static let panelStillHeight = CGFloat(56)
    /// The seek disc that shows the jump and the width of the silent pause area in the picture's middle (wish: `size.player-seek-disc`).
    public static let playerSeekDisc = CGFloat(108)
    public static let playerCenterTapHeight = CGFloat(132)
    /// A glyph button in the player's header row: `Size.controlHeight` wide, this tall (wish: `size.player-glyph-button-h`).
    public static let playerGlyphButtonHeight = CGFloat(40)
    /// The title keeps at least this width in a narrow window before it is cut with "…" (wish: `size.player-title-min`).
    public static let playerTitleMinWidth = CGFloat(96)
    /// Height of the meta line under the player title (wish: `size.player-meta-row`).
    public static let playerMetaRowHeight = CGFloat(18)
    /// The line under a sheet's title sits this much closer to it than the sheet's inset (wish: `spacing.sheet-title-lift`).
    public static let sheetTitleLift = CGFloat(10)
    /// A sheet row with a glyph column (together: create, join) (wish: `size.sheet-row`).
    public static let sheetRowHeight = CGFloat(58)
    public static let sheetRowGlyph = CGFloat(17)
    public static let sheetRowGlyphColumn = CGFloat(26)
    /// The counter on the header badge sits this far from the glyph's corner (wish: `spacing.badge-counter-offset`).
    public static let badgeCounterOffset = (compact: CGFloat(9), wide: CGFloat(-2), down: CGFloat(4))
    /// A header badge appears from this scale (wish: `motion.badge-appear-scale`).
    public static let badgeAppearScale = CGFloat(0.85)
    /// Widest the subtitle look preview grows on iPad (wish: `size.subtitle-look-max`).
    public static let subtitleLookMaxWidth = CGFloat(640)
    /// The ground fades out under the subtitle preview over this height (wish: `size.look-fade`).
    public static let lookFadeHeight = CGFloat(20)
    /// A row's strip underneath is pulled this close to the row (wish: `spacing.row-strip-lift`).
    public static let rowStripLift = CGFloat(6)
    /// The undo card under the subtitle look (wish: `size.undo-card`).
    public static let undoCardHeight = CGFloat(52)
}

// Video player, frame A with the glass sheet (reason: the player menu design).
extension SwiftlyPending {
    /// The player's side margin, top and bottom margin (the player menu design).
    public static let playerSide = CGFloat(62)
    public static let playerTop = CGFloat(20)
    public static let playerBottom = CGFloat(16)
    /// The gap between two glass controls of the player (the player menu design).
    public static let playerControlGap = CGFloat(8)
    /// The timeline's baseline over the bottom edge: the row of glass buttons (16 + 40) and a small gap (the player menu design).
    public static let playerTimelineLift = CGFloat(58)
    /// The sheet of a player menu: one height for every menu, so nothing jumps when one turns into another (the player menu design).
    public static let playerSheetHeight = CGFloat(300)
    /// The sheet's top corners (the player menu design; inner pictures 12).
    public static let playerSheetRadius = CGFloat(32)
    /// A segment in the sheet (every single choice: speed, picture, sleep timer, quality) (the player menu design).
    public static let playerSegmentHeight = CGFloat(32)
    /// The grab handle of the sheet (the player menu design).
    public static let playerGrabWidth = CGFloat(36)
    public static let playerGrabHeight = CGFloat(5)
    /// The blur behind the sheet grows from 0 to this while it opens (the player menu design).
    public static let playerSheetBlur = CGFloat(20)
    /// Controls fade in and out by opacity only (the player menu design).
    public static let playerControlFade = 0.2
    /// A swipe down closes the sheet past this distance, or with this speed in points per second (the player menu design).
    public static let playerSheetCloseDistance = CGFloat(90)
    public static let playerSheetCloseSpeed = CGFloat(600)
    /// The sheet's header: the title row and the round close button (the player menu design: `.mh` 32 high, 16 under it, `.x` 32).
    public static let playerSheetHeader = CGFloat(32)
    /// The full-screen menu (every player menu opens full screen with the flat glass, no corners): the narrowest a
    /// column of a level may get before the columns stack, and the side margin at least; the open scale comes from `Motion.menu`.
    public static let playerMenuColumnMin = CGFloat(150)
    /// The widest a column of a level gets (Ton, Untertitel, a pushed level): lists stay lists and never stretch across the
    /// whole screen ("warum die so riesig über den ganzen Bildschirm von links nach rechts").
    public static let playerMenuColumnWidth = CGFloat(300)
    #if os(tvOS)
    /// Apple TV: the sheet keeps the TV's safe margins (the player lays it over the whole screen).
    public static let playerMenuSide = CGFloat(80)
    #else
    public static let playerMenuSide = CGFloat(20)
    #endif
    /// From this short side a sheet centres its content (an iPad either way round; a phone never reaches it).
    public static let playerSheetCentredMinWidth = CGFloat(700)
    /// **The player sheet on Apple TV**: the same sheet as on iPhone and iPad, every measure doubled for ten feet, with the
    /// same design and the same glass.
    #if os(tvOS)
    public static let sheetTV = CGFloat(2)
    #else
    public static let sheetTV = CGFloat(1)
    #endif
    public static let playerSheetHeaderGap = CGFloat(16) * sheetTV
    /// The sheet's header row: the round controls' height; on Apple TV the title's line.
    #if os(tvOS)
    public static let playerSheetHeaderHeight = CGFloat(80)
    #else
    public static let playerSheetHeaderHeight = CGFloat(40)
    #endif
    /// The columns of the sheet's levels: gap between columns, between group rows; a row's height; the column label (v2 `.cols`, `.rw`, `.lab`).
    public static let playerSheetColumnGap = CGFloat(24) * sheetTV
    public static let playerSheetGroupGap = CGFloat(16) * sheetTV
    public static let playerSheetRow = CGFloat(44) * sheetTV
    /// A segment's item hugs its label with this at each side (the strips are as wide as their content, never stretched).
    public static let playerSheetSegmentPad = CGFloat(12)
    public static let playerSheetCheckColumn = CGFloat(20) * sheetTV
    public static let playerSheetLabel = TypeToken(size: 12 * Double(sheetTV), weight: .semibold, tracking: 0.24, lineHeight: 16 * Double(sheetTV))
    public static let playerSheetRowText = TypeToken(size: 15 * Double(sheetTV), weight: .medium, tracking: 0, lineHeight: 18 * Double(sheetTV))
    public static let playerSheetRowTextOn = TypeToken(size: 15 * Double(sheetTV), weight: .semibold, tracking: 0, lineHeight: 18 * Double(sheetTV))
    public static let playerSheetSegmentText = TypeToken(size: 13, weight: .semibold, tracking: 0, lineHeight: 16)
    #if os(tvOS)
    /// On Apple TV the sheet's title is a page title: the TV's title-large token (48/700), the player's own title size.
    public static let playerSheetTitle = TypeToken(size: 48, weight: .bold, tracking: 0, lineHeight: 58)
    #else
    public static let playerSheetTitle = TypeToken(size: 17 * Double(sheetTV), weight: .semibold, tracking: 0, lineHeight: 20 * Double(sheetTV))
    #endif
    public static let playerSheetHint = TypeToken(size: 12 * Double(sheetTV), weight: .regular, tracking: 0, lineHeight: 16 * Double(sheetTV))
    /// **TV only, Apple TV and Android TV alike** (a TV point is half a tvOS point): the channel's name on a card without a logo (18 pt)
    /// and the label of the skip pill (28 pt) (wish: `type.tv-channel-name`, `type.tv-skip-label`).
    public static let tvChannelName = TypeToken(size: 9 * Double(sheetTV), weight: .semibold, tracking: 0, lineHeight: 11 * Double(sheetTV))
    public static let tvSkipLabel = TypeToken(size: 14 * Double(sheetTV), weight: .semibold, tracking: 0, lineHeight: 17 * Double(sheetTV))
    /// White on the glass sheet: the quiet fill of a segment track and the close button, the chosen segment, the caption, the dim value (v2 `--fill-quiet`, `--fill-sel`, `.lab`, `--t-dim`, `.seg span`).
    public static let playerSheetFillQuiet = SwiftlyTokens.Colors.playerSheetFillQuiet
    public static let playerSheetFillSelected = SwiftlyTokens.Colors.playerSheetFillSelected
    public static let playerSheetCaption = SwiftlyTokens.Colors.playerSheetCaption
    public static let playerSheetDim = SwiftlyTokens.Colors.playerSheetDim
    /// The line under the player title ("S1 · F3 · Name"): 13 on 16, white at 72 % (v2 `.head .s`).
    public static let playerTitleSub = SwiftlyTokens.Colors.playerTitleSub
    public static let playerSheetSegmentInk = SwiftlyTokens.Colors.playerSheetSegmentInk
    /// The tile of the sheet's strip (episode, chapter): 162 x 91, corners 12, 12 between tiles, the picture's ground, the name and the "Läuft" mark (v2 `.ep`).
    public static let playerTileWidth = CGFloat(162)
    public static let playerTileHeight = CGFloat(91)
    public static let playerTileRadius = CGFloat(12)
    public static let playerTileGap = CGFloat(12)
    public static let playerTileGround = SwiftlyTokens.Colors.playerTileGround
    public static let playerTileName = TypeToken(size: 13, weight: .semibold, tracking: 0, lineHeight: 16)
    public static let playerTileNow = TypeToken(size: 11, weight: .bold, tracking: 0, lineHeight: 16)
    /// The next-episode card (v2 `.nx`): glass 340 wide, corners 24, 12 inside; the still 96 x 54 with corners 12; two lines beside it,
    /// under them two pills of 40 (the quiet one and the filled one that counts down).
    public static let playerNextWidth = CGFloat(340)
    public static let playerNextRadius = CGFloat(24)
    public static let playerNextPad = CGFloat(12)
    public static let playerNextThumbWidth = CGFloat(96)
    public static let playerNextThumbHeight = CGFloat(54)
    public static let playerNextThumbRadius = CGFloat(12)
    public static let playerNextKicker = TypeToken(size: 12, weight: .semibold, tracking: 0, lineHeight: 16)
    public static let playerNextTitle = TypeToken(size: 15, weight: .semibold, tracking: 0, lineHeight: 20)
    public static let playerNextPill = TypeToken(size: 15, weight: .semibold, tracking: 0, lineHeight: 20)
    /// The filled pill before it has run (v2 `.pill.fill`): white at 62 %, dark text; the run fills it white.
    public static let playerNextPillFill = SwiftlyTokens.Colors.playerNextPillFill
    /// The lit copy of the skip pill (v2 `.pill.sk .lit`): white at 92 %, ink `playerNextPillInk`, swept in from the left over the display time.
    public static let playerSkipLit = SwiftlyTokens.Colors.playerSkipLit
    /// The slot's parts (skip pill, card) rise 8 pt in 0.25 s and leave in 0.18 s; an episode change takes 0.45 s, the old picture
    /// to 94 % and half bright, the new one in from a 4 pt blur, the head shows the episode for 3 s (v2 "Bewegung").
    public static let playerSlotRise = CGFloat(8)
    public static let playerSlotIn = 0.25
    public static let playerSlotOut = 0.18
    public static let playerChangeTime = 0.45
    public static let playerChangeScale = CGFloat(0.94)
    public static let playerChangeDim = 0.5
    public static let playerChangeBlur = CGFloat(4)
    public static let playerChangeHead = 3.0
    public static let playerNextPillInk = SwiftlyTokens.Colors.playerInkOnWhite
    public static let playerTileNowInk = SwiftlyTokens.Colors.playerInkOnWhite
    /// White of the ring, the "Läuft" mark and the progress line, and the line's track (v2 `.ep .im`).
    public static let playerTileWhite = SwiftlyTokens.Colors.baseWhite
    public static let playerTileTrack = SwiftlyTokens.Colors.playerTileTrack
}

// Film and series header picture (parallax like Apple TV).
extension SwiftlyPending {
    /// How fast the header picture goes up while the page scrolls: half the speed of the content (Apple TV's title pages).
    public static let heroParallaxSpeed = CGFloat(0.5)
    /// The clip under the picture reaches this far up, so the stretch on overscroll is never cut at the top.
    public static let heroClipReach = CGFloat(4000)
}

// Player controls' hierarchy on the iPhone (the buttons were "viel zu groß", title and time matter more).
extension SwiftlyPending {
    /// The player title on the iPhone: 17 as in v2 (`.head .t`), semibold (the rest must be like the design; was 22).
    public static let playerHeadSize = CGFloat(20)
}

// The pills under the scrubber on the iPhone: two steps smaller than the 40 pt round controls (still
// "zu groß", and they "fliegen zu weit oben": the gap to the timeline was smaller than the gap to the bottom of the phone).
extension SwiftlyPending {
    /// Height of a player pill (Folgen, Untertitel & Ton, Einstellungen) on the iPhone (wish: `size.player-pill` 32; was 36).
    public static let playerPillHeight = CGFloat(28)
    /// The symbol in such a pill (wish: `size.player-pill-glyph` 16; was 18).
    public static let playerPillGlyph = CGFloat(14)
    /// The row of pills over the bottom safe area on the iPhone (wish: `spacing.player-row-bottom` 4; was 16). The gap to the
    /// timeline above is the design's (`playerTimelineLift`); the phone's own 38 pt gap (`spacing.player-row-gap`) put the
    /// bar mid-screen in landscape and went later
    public static let playerRowBottom = CGFloat(4)
    /// Player episode strip (values as they were inline): the "Läuft" badge's glyph size and its inset from the
    /// tile's corner, the gap between the strip and its caption (wish: `type.player-tile-now-glyph` 9,
    /// `spacing.player-tile-now-inset` 10, `spacing.player-strip-caption` 14).
    public static let playerTileNowGlyph = CGFloat(9)
    public static let playerTileNowInset = CGFloat(10)
    public static let playerStripCaptionGap = CGFloat(14)
    /// Player settings sheet: room above and below the hairline between the picks and the rest (wish:
    /// `spacing.player-sheet-line` 6).
    public static let playerSheetLineGap = CGFloat(6)
    /// Launch with nothing stored: the three colour fields beside the accent under the blur, and the picked circle's
    /// flight, SwiftUI's default spring 0.5 / 0.825 (wish: `color.launch-field-1..3`, `motion.launch-flight`).
    public static let launchField1 = SwiftlyTokens.Colors.launchField1
    public static let launchField2 = SwiftlyTokens.Colors.launchField2
    public static let launchField3 = SwiftlyTokens.Colors.launchField3
    public static let launchFlight = Animation.spring(response: 0.5, dampingFraction: 0.825)
}
