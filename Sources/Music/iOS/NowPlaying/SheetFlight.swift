import SwiftlyDesign
import SwiftUI

// The flight of the Wiedergabe sheet: everything that depends on how far the sheet is open is computed
// per frame from ONE value (`SheetFlight`) by animatable modifiers, so the card, the cover and the text
// layer take the same position from the same number. Ported from the old app (`Flugstand`, `Kartenlage`,
// `Huellenflug`, `Anteilsdeckung`, `Wegdeckung`, `Fangflaeche`).
//
// Why not `matchedGeometryEffect`: it knows "here" and "there" and nothing in between, and the finger
// needs every position in between.

private typealias Tok = SwiftlyDesignTokens.Touch
private typealias Pal = SwiftlyDesignTokens.Palette

/// Mixing helpers.
enum SheetMix {
    static func value(_ a: CGFloat, _ b: CGFloat, _ t: CGFloat) -> CGFloat { a + (b - a) * t }

    static func rect(_ a: CGRect, _ b: CGRect, _ t: CGFloat) -> CGRect {
        CGRect(x: value(a.minX, b.minX, t), y: value(a.minY, b.minY, t),
               width: value(a.width, b.width, t), height: value(a.height, b.height, t))
    }

    /// 0 up to `from`, 1 from `to`, linear between.
    static func ramp(_ t: CGFloat, from: CGFloat, to: CGFloat) -> CGFloat {
        min(max((t - from) / max(to - from, 0.0001), 0), 1)
    }
}

/// A plain colour that can be mixed (the tint comes from the cover; the ground is a token).
struct SheetRGB: Equatable, Sendable {
    var red: Double
    var green: Double
    var blue: Double

    init(red: Double, green: Double, blue: Double) {
        self.red = red; self.green = green; self.blue = blue
    }

    /// From a design token (`0xRRGGBBAA`); the alpha is ignored.
    init(token rgba: UInt32) {
        self.init(red: Double((rgba >> 24) & 0xFF) / 255,
                  green: Double((rgba >> 16) & 0xFF) / 255,
                  blue: Double((rgba >> 8) & 0xFF) / 255)
    }

    var color: Color { Color(.sRGB, red: red, green: green, blue: blue, opacity: 1) }   // token-lint: allow tint derived from the cover, not a token

    static func mix(_ a: SheetRGB, _ b: SheetRGB, _ t: Double) -> SheetRGB {
        SheetRGB(red: a.red + (b.red - a.red) * t, green: a.green + (b.green - a.green) * t,
                 blue: a.blue + (b.blue - a.blue) * t)
    }

    /// The sheet ground (token `surface.base`).
    static let ground = SheetRGB(token: SwiftlyDesignTokens.Palette.surfaceBase)
}

/// **Where everything stands**, in screen coordinates (origin top left, safe areas included).
struct SheetGeometry: Equatable {
    /// The mini player at rest.
    let mini: CGRect
    /// The open sheet.
    let full: CGRect
    let miniCover: CGRect
    /// The cover in the Wiedergabe view: as wide as the column (the screen minus `columnInset` per side), lower on tall
    /// phones and smaller on short ones (`SheetRows`).
    let bigCover: CGRect
    /// Where the rows of the Wiedergabe stand, counted from the sheet's top edge.
    let rows: SheetRows
    /// The text column: the screen minus `columnInset` per side.
    let column: CGRect
    /// The cover in the head of lyrics/queue (phase B); it stays here so nothing is rebuilt later.
    let headCover: CGRect
    /// The safe area at the bottom (the home indicator): the sheet content keeps clear of it.
    let bottomInset: CGFloat
    /// "Cover im Player: Randlos" (`PlayerCover`): the cover runs edge to edge from the top of the sheet.
    let borderless: Bool
    /// Regular width (iPad): the mini player, the cover and the rows stand in a centred column instead of the screen's width.
    let wide: Bool
    /// iPad, the sheet wider than tall: the cover stands left, the rows and the panes in the column on the right.
    let landscape: Bool

    // Measures of draft 7 that have no token yet (listed in the A3 STATUS).
    static let miniHeight: CGFloat = MiniLook.height
    static let miniSide: CGFloat = MiniLook.side
    static let miniAboveBar: CGFloat = MiniLook.aboveBar
    static let miniCoverSide: CGFloat = MiniLook.coverSide
    static let miniCoverCorner: CGFloat = MiniLook.coverCorner
    static let miniCorner: CGFloat = MiniLook.corner
    static let headCoverSide: CGFloat = 48         // token-lint: allow old app head cover, no token yet
    /// How far the tab bar travels down while the sheet opens (old `Leistenfahrt`).
    static let barTravel: CGFloat = 110            // token-lint: allow old app bar travel, no token yet

    // The rows of the Wiedergabe (see `SheetRows`).
    static let columnInset: CGFloat = 26           // token-lint: allow Apple Music side margin (24-28), no token yet
    static let infoHeight: CGFloat = 46            // token-lint: allow title 20 + artist 17 rows, no token yet
    static let seekHeight: CGFloat = 36            // token-lint: allow seek bar and times, no token yet
    static let transportHeight: CGFloat = 64       // token-lint: allow draft 7 transport row, no token yet
    static let actionsHeight: CGFloat = 44         // token-lint: allow draft 7 action row, no token yet
    /// Regular width: the mini player's capsule is as wide as the Player's iPad capsule (`SwiftlyMiniTheme.padWidth`).
    static let wideMiniWidth: CGFloat = SwiftlyMiniTheme.padWidth
    /// Regular width: the Wiedergabe's column (cover, rows, panes); the cover is as wide as the column at most.
    static let wideColumnWidth: CGFloat = 520      // token-lint: allow iPad Wiedergabe column, no token yet

    /// Landscape: the space left and right of the cover/column pair.
    static let landscapeMargin: CGFloat = 48       // token-lint: allow iPad landscape Wiedergabe side margin, no token yet
    /// Landscape: the gap between the cover and the right column.
    static let landscapeGap: CGFloat = 56          // token-lint: allow iPad landscape cover to column gap, no token yet
    /// Landscape: the cover is at most this wide (it is also limited by the sheet's height).
    static let landscapeCoverMax: CGFloat = 560    // token-lint: allow iPad landscape cover side, no token yet
    /// Landscape: the right column is at least this wide before the cover gives way.
    static let landscapeColumnMin: CGFloat = 400   // token-lint: allow iPad landscape column, no token yet

    init(size: CGSize, insets: EdgeInsets, barHeight: CGFloat, borderless: Bool = PlayerCover.borderless, wide: Bool = false, railInset: CGFloat = 0) {
        self.borderless = borderless && !wide
        self.wide = wide
        let isLandscape = wide && size.width > size.height
        self.landscape = isLandscape
        let width = size.width
        let total = size.height + insets.top + insets.bottom
        // Read the safe area before ignoring it: the sheet starts just under the status bar.
        let top = max(insets.top - 4, 24)
        full = CGRect(x: 0, y: top, width: width, height: total - top)
        bottomInset = insets.bottom
        // iPad: the mini player stands centred over the page, right of the rail (`MusicRoot` pads it by the rail's width),
        // so the flight starts from where it is drawn.
        let rail = wide ? railInset : 0
        let miniWidth = wide ? min(width - rail - 2 * Self.miniSide, Self.wideMiniWidth) : width - 2 * Self.miniSide
        let miniSide = rail + (width - rail - miniWidth) / 2
        let miniTop = total - insets.bottom - barHeight - Self.miniAboveBar - Self.miniHeight
        mini = CGRect(x: miniSide, y: miniTop, width: miniWidth, height: Self.miniHeight)
        miniCover = CGRect(x: mini.minX + MiniLook.coverLead, y: mini.midY - Self.miniCoverSide / 2,
                           width: Self.miniCoverSide, height: Self.miniCoverSide)
        let inset = CGFloat(Tok.musicSheetInset)
        if isLandscape {
            // Cover left, column right, the pair centred; the cover is also limited by the height below the grabber row.
            let usable = width - 2 * Self.landscapeMargin - Self.landscapeGap
            let tall = full.height - SheetRows.topRow - SheetRows.bottomGap - max(insets.bottom, 0) - 2 * SheetRows.gapMin[0]
            // The floor holds only while the height has room for it; in a short window the cover shrinks instead of overlapping.
            let side = min(max(min(Self.landscapeCoverMax, tall, usable - Self.landscapeColumnMin), SheetRows.coverFloor), max(tall, 0))
            let columnWidth = min(usable - side, Self.wideColumnWidth)
            let pair = side + Self.landscapeGap + columnWidth
            let left = (width - pair) / 2
            let coverY = top + SheetRows.topRow + (full.height - SheetRows.topRow - max(insets.bottom, 0) - SheetRows.bottomGap - side) / 2
            column = CGRect(x: left + side + Self.landscapeGap, y: top, width: columnWidth, height: full.height)
            rows = SheetRows(landscapeHeight: full.height, cover: side, coverTop: coverY - top, bottomInset: insets.bottom)
            bigCover = CGRect(x: left, y: coverY, width: side, height: side)
            // The cover stays where it is while lyrics or the queue show.
            headCover = bigCover
            return
        }
        let columnWidth = wide ? min(width - 2 * Self.columnInset, Self.wideColumnWidth) : width - 2 * Self.columnInset
        let columnSide = (width - columnWidth) / 2
        column = CGRect(x: columnSide, y: top, width: columnWidth, height: full.height)
        rows = SheetRows(height: full.height, columnWidth: self.borderless ? width : column.width, bottomInset: insets.bottom)
        bigCover = CGRect(x: (width - rows.cover) / 2, y: borderless ? top : top + rows.coverTop, width: rows.cover, height: rows.cover)
        headCover = CGRect(x: columnSide, y: top + inset, width: Self.headCoverSide, height: Self.headCoverSide)
    }

    /// The room above the seek bar for lyrics and queue, counted from the bottom of the sheet (the info row's slot is
    /// part of it: it is empty while the head shows).
    var paneBottomInset: CGFloat { full.height - rows.seekTop }

    /// The way of the top edge from open to the mini player.
    var travel: CGFloat { max(mini.minY - full.minY, 1) }
}

/// **Where the rows of the Wiedergabe stand** (top row, cover, title row, seek bar, transport, action row), counted
/// from the sheet's top edge. The sheet uses the whole height, like Apple Music and Spotify: the fixed parts keep
/// their size, the free height spreads over the five gaps (mostly above and below the cover, never as one empty
/// block at the top), and on a short phone the cover gives way first, then the gaps shrink.
struct SheetRows: Equatable {
    let coverTop: CGFloat
    let cover: CGFloat
    let infoTop: CGFloat
    let seekTop: CGFloat
    let transportTop: CGFloat
    let actionsTop: CGFloat

    /// The grabber's row under the status bar.
    static let topRow: CGFloat = 32             // token-lint: allow grabber row, no token yet
    /// The action row's distance to the bottom safe area.
    static let bottomGap: CGFloat = 24          // token-lint: allow Spotify/Apple Music bottom gap (16-28), no token yet
    /// The cover never gets smaller than this before the gaps shrink.
    static let coverFloor: CGFloat = 200        // token-lint: allow smallest cover, no token yet
    /// Smallest and weight of the five gaps: top row to cover, cover to title, title to seek bar, seek bar to
    /// transport, transport to the action row. Spare height is shared by the weights.
    static let gapMin: [CGFloat] = [28, 32, 18, 16, 8]    // token-lint: allow gaps measured on Spotify (393x852: 49, 65, 26, 19, 10), no token yet
    static let gapWeight: [CGFloat] = [3, 4, 1, 1, 1]     // token-lint: allow gap weights, no token yet

    /// Landscape (iPad): the info row at the top of the right column, the action row at the bottom, seek bar and
    /// transport above it; what lies between info row and seek bar is the room of lyrics and queue.
    init(landscapeHeight height: CGFloat, cover side: CGFloat, coverTop: CGFloat, bottomInset: CGFloat) {
        cover = side
        self.coverTop = coverTop
        infoTop = Self.topRow + Self.gapMin[0]
        actionsTop = height - max(bottomInset, 0) - Self.bottomGap - SheetGeometry.actionsHeight
        transportTop = actionsTop - Self.gapMin[4] - SheetGeometry.transportHeight
        seekTop = transportTop - Self.gapMin[3] - SheetGeometry.seekHeight
    }

    init(height: CGFloat, columnWidth: CGFloat, bottomInset: CGFloat) {
        let fixed = Self.topRow + SheetGeometry.infoHeight + SheetGeometry.seekHeight + SheetGeometry.transportHeight
            + SheetGeometry.actionsHeight + Self.bottomGap + max(bottomInset, 0)
        let minSum = Self.gapMin.reduce(0, +)
        var side = columnWidth
        var spare = height - fixed - side - minSum
        var shrink: CGFloat = 1
        if spare < 0 {
            // Short phone: the cover shrinks first, then the gaps.
            side = max(Self.coverFloor, side + spare)
            spare = height - fixed - side - minSum
            if spare < 0 {
                let room = height - fixed - side
                if room >= 0 {
                    shrink = room / minSum
                } else {
                    // Too short even with closed gaps: the cover gives way below its floor (like the lyrics head), never overlaps the rows.
                    side = max(height - fixed, 0)
                    shrink = 0
                }
                spare = 0
            }
        }
        let weights = Self.gapWeight.reduce(0, +)
        let gaps = zip(Self.gapMin, Self.gapWeight).map { $0 * shrink + spare * $1 / weights }
        cover = side
        coverTop = Self.topRow + gaps[0]
        infoTop = coverTop + side + gaps[1]
        seekTop = infoTop + SheetGeometry.infoHeight + gaps[2]
        transportTop = seekTop + SheetGeometry.seekHeight + gaps[3]
        actionsTop = transportTop + SheetGeometry.transportHeight + gaps[4]
    }
}

/// **The state of the motion as the animatable modifiers see it.** Share, head and offset run under the
/// spring; the top edge and the travel stand fixed.
struct SheetFlight: Equatable {
    /// 0 the mini player, 1 the open sheet (can go below 0 while the spring overshoots).
    var share: CGFloat
    /// 0 Wiedergabe with the big cover, 1 lyrics/queue head (phase B).
    var head: CGFloat
    /// How far the finger hangs the open sheet down (negative: rubber band up).
    var offset: CGFloat
    let top: CGFloat
    let travel: CGFloat

    typealias AnimatableData = AnimatablePair<AnimatablePair<CGFloat, CGFloat>, CGFloat>
    var animatableData: AnimatableData {
        get { AnimatablePair(AnimatablePair(share, head), offset) }
        set {
            share = newValue.first.first
            head = newValue.first.second
            offset = newValue.second
        }
    }

    /// Only share and offset, for parts that know nothing of the head (card, opacity by path).
    typealias PathData = AnimatablePair<CGFloat, CGFloat>
    var pathData: PathData {
        get { AnimatablePair(share, offset) }
        set {
            share = newValue.first
            offset = newValue.second
        }
    }

    /// **The share used for mixing, never below the mini player.** When the card overshoots the mini
    /// player everything moves down together (`afterSpring`) instead of deforming.
    var form: CGFloat { max(share, 0) }
    var afterSpring: CGFloat { -min(share, 0) * travel }

    /// **How far the card is on its way**: 1 open, 0 the mini player; a finger pulling down counts at once.
    var path: CGFloat { min(max(share - max(offset, 0) / max(travel, 1), 0), 1) }

    /// The card top plus offset, in screen coordinates. Open, the card runs up under the status bar to the screen's
    /// top edge (Apple Music); the content stays under the status bar (`contentLift`).
    func cardRect(mini: CGRect, full: CGRect) -> CGRect {
        let open = CGRect(x: full.minX, y: full.minY - top, width: full.width, height: full.height + top)
        return SheetMix.rect(mini, open, form).offsetBy(dx: 0, dy: offset + afterSpring)
    }

    /// **The cover**, mixed from three places. **The offset goes on top, never into the mix** (old app,
    /// 25.09.: a fast close made the cover jump up): share and offset both run to 0 under one spring, but
    /// their product does not.
    func coverRect(mini: CGRect, big: CGRect, head headRect: CGRect) -> CGRect {
        let target = SheetMix.rect(big, headRect, self.head)
        return SheetMix.rect(mini, target, form).offsetBy(dx: 0, dy: offset + afterSpring)
    }
}

// MARK: - Modifiers

/// What the card's ground follows: the song, its tones and the blurred cover. Equal while it is the same song
/// and the same tones (the picture is not compared).
struct GroundValue: Equatable {
    let id: String
    let tints: SheetTints
    let wash: UIImage?

    static func == (a: Self, b: Self) -> Bool { a.id == b.id && a.tints == b.tints }
}

/// **The card**: the surface that is the mini player at the start and the sheet at the end.
///
/// Glass → opaque: the blur is drawn only while the card is nearly the mini player (path < 0.12) and
/// switched off by path under an opaque ground, never animated. The opaque colour mixes from `tint/mini`
/// (89 %) to the sheet ground by path; the Wiedergabe wash (`SheetWash`: tint gradient, blurred cover, shade,
/// grain) comes in over it by path. Everything animatable is transform or opacity; the blur radius never
/// changes. The mini player's float shadow stands outside the card and fades out by path.
nonisolated struct SheetCardLayout: ViewModifier, Animatable {
    var flight: SheetFlight
    let geo: SheetGeometry
    let ground: GroundValue
    let now: NowPlayingSource
    let stage: Bool
    let presence: SheetPresence

    var animatableData: SheetFlight.PathData {
        get { flight.pathData }
        set { flight.pathData = newValue }
    }

    /// The blur is on below this path.
    static let glassUntil: CGFloat = 0.12
    /// How far the content stays behind the top edge while the card is the mini player.
    static let contentLag: CGFloat = 64

    @MainActor func body(content: Content) -> some View {
        let _ = SheetProbe.body("SheetCardLayout")
        let _ = presence.remember(flight)
        let l = flight.form
        let card = flight.cardRect(mini: geo.mini, full: geo.full)
        let _ = SheetProbe.card(stage: stage, share: flight.share, offset: flight.offset, cardTop: card.minY)
        let corner = flight.cardCorner(card)
        let tail = 400 * l
        let w = Theme.motionReduced ? 1 : flight.path
        // At rest the same layers as the part's capsule (`MiniGlass`): the material, the mini glass and its edge, no tint.
        // They give way to an opaque mix (glass base, then the ground by path) over the first stretch.
        let solid = SheetMix.ramp(w, from: 0, to: Self.glassUntil)
        let base = SheetRGB(token: 0x121214FF)   // token-lint: allow mini glass rgb (`SwiftlyTokens.Colors.glassMini`), opaque stand-in
        let fill = SheetRGB.mix(base, .ground, Double(w))
        let shape = RoundedRectangle(cornerRadius: corner, style: .continuous)
        ZStack(alignment: .top) {
            Rectangle().fill(SwiftlyTokens.Colors.glassMini.color).opacity(1 - solid)
            Rectangle().fill(fill.color).opacity(solid)
            // The wash is as tall as the open sheet; when a finger lifts the sheet this tone stands below it, so
            // the page ground never shows at the bottom edge (it was the grey).
            Rectangle().fill(ground.tints.deep.color)
                .opacity(w)
            if !SheetCut.on("wash") { GroundSwap(value: ground) { g in
                // One texture: the gradient, the blurred cover, the shade and the grain fade as one layer instead of
                // an offscreen group of four every frame.
                WashLayer(tints: g.tints, wash: g.wash, size: geo.openCardSize, lift: geo.full.minY, tag: g.id)
            }
            .frame(width: geo.openCardSize.width, height: geo.openCardSize.height)
            .frame(maxHeight: .infinity, alignment: .top)
            .opacity(w) }
        }
        .frame(width: max(card.width, 1), height: max(card.height + tail, 1), alignment: .top)
        .overlay {
            shape.strokeBorder(SwiftlyTokens.Colors.glassMiniEdge.color, lineWidth: MiniLook.edgeWidth)
                .opacity(1 - w)
        }
        .overlay {
            // The open sheet's 1 pt edge (draft 7).
            shape.strokeBorder(Color(token: Pal.musicHairline), lineWidth: 1)   // token-lint: allow draft 7 sheet edge, no token yet
                .opacity(w * flight.edgeShown(card))
        }
        .clipShape(shape)
        .background(alignment: .top) {
            // lint-components: allow glass-check: allow the mini player is not Swiftly glass (own look). The mini player's own material: a fixed corner so no mask is recomputed per frame.
            if !SheetCut.on("blur") { Rectangle().fill(.ultraThinMaterial)
                .frame(width: max(card.width, 1), height: max(card.height, 1))
                .clipShape(RoundedRectangle(cornerRadius: SheetGeometry.miniCorner, style: .continuous))
                .opacity(w < Self.glassUntil ? 1 : 0) }
        }
        .frame(width: max(card.width, 1), height: max(card.height, 1), alignment: .top)
        .offset(x: card.minX, y: card.minY)
    }
}

/// **The content layer** (everything but the cover): hangs at the top edge of the card, stays behind it
/// while the card is the mini player, is clipped by the card shape, and fades in by the PATH (0.5 → 0.97),
/// at the finger and in the spring alike.
nonisolated struct SheetContentLayer: ViewModifier, Animatable {
    var flight: SheetFlight
    let geo: SheetGeometry

    var animatableData: SheetFlight.PathData {
        get { flight.pathData }
        set { flight.pathData = newValue }
    }

    @MainActor func body(content: Content) -> some View {
        let l = flight.form
        let card = flight.cardRect(mini: geo.mini, full: geo.full)
        let corner = flight.cardCorner(card)
        let contentTop = card.minY + flight.contentLift + (1 - l) * SheetCardLayout.contentLag
        let fade = Theme.motionReduced ? 1 : SheetMix.ramp(flight.path, from: 0.5, to: 0.97)
        content
            .mask(alignment: .topLeading) {
                if SheetCut.on("mask") { Rectangle() } else {
                RoundedRectangle(cornerRadius: corner, style: .continuous)
                    .frame(width: max(card.width, 1), height: max(card.height + 400 * l, 1))
                    .offset(x: card.minX, y: card.minY - contentTop) }
            }
            .opacity(SheetCut.on("fade") ? 1 : fade)
            .offset(y: contentTop)
    }
}

/// **The mini player's own text and glyphs on the card**, only on the first stretch of the way (path 0 →
/// 0.25): they ride with the card's top left.
nonisolated struct SheetPillRest: ViewModifier, Animatable {
    var flight: SheetFlight
    let geo: SheetGeometry

    var animatableData: SheetFlight.PathData {
        get { flight.pathData }
        set { flight.pathData = newValue }
    }

    @MainActor func body(content: Content) -> some View {
        let card = flight.cardRect(mini: geo.mini, full: geo.full)
        let fade = Theme.motionReduced ? 0 : 1 - SheetMix.ramp(flight.path, from: 0, to: 0.25)
        content
            .frame(width: max(card.width, 1), height: geo.mini.height, alignment: .leading)
            .opacity(fade)
            .offset(x: card.minX, y: card.minY)
    }
}

/// **The cover flies**: the only element that moves between mini player and sheet. Position and size are
/// mixed per frame; the corner mixes from the mini cover's to the sheet cover's (`cornerTile`). A new song
/// slides in as a carousel (`SongCarousel`, a step as wide as the sheet, so the new cover enters exactly as
/// the old one leaves); the soft shadow of the big cover fades in on the way.
nonisolated struct SheetCoverFlight: ViewModifier, Animatable {
    var flight: SheetFlight
    let geo: SheetGeometry
    let song: SongCover
    let step: Int
    /// Paused, the open cover steps back a little and grows again on play, like Apple Music.
    var playing: Bool = true

    var animatableData: SheetFlight.AnimatableData {
        get { flight.animatableData }
        set { flight.animatableData = newValue }
    }

    /// The big cover's shadow (draft 7: #00000066, y 12, blur 32 = radius 16).
    private static let shadowRadius: CGFloat = 16   // token-lint: allow draft 7 cover shadow, no token yet
    private static let shadowY: CGFloat = 12        // token-lint: allow draft 7 cover shadow, no token yet
    /// The paused cover's size against the playing one, and the spring between them (Apple Music: a soft step back; a tap has no momentum, so no bounce).
    private static let pausedScale: CGFloat = 0.86  // token-lint: allow paused cover step back, no token yet
    private static let pauseSpring = Animation.spring(response: 0.38, dampingFraction: 1.0)

    @MainActor func body(content: Content) -> some View {
        let r = flight.coverRect(mini: geo.miniCover, big: geo.bigCover, head: geo.headCover)
        let _ = SheetProbe.cover(top: r.minY)
        // The cover is laid out once at the size of the open sheet and only scaled and moved per frame
        // (transform, no layout, no new picture size, no new shadow shape). Corner and hairline are divided by
        // the scale so they look the same as before.
        let big = geo.bigCover
        let scale = max(r.width / max(big.width, 1), 0.001)
        // Borderless: no corner and no shadow on the big cover; it gets its corner back as it shrinks into the head row.
        let borderless = geo.borderless
        let openCorner = borderless ? Theme.cornerTile * SheetMix.ramp(flight.head, from: 0, to: 1) : Theme.cornerTile
        let corner = SheetMix.value(SheetGeometry.miniCoverCorner, openCorner, min(flight.form, 1)) / scale
        let melt = borderless ? SheetMix.ramp(flight.form * (1 - flight.head), from: 0.4, to: 1) : 0
        let shape = RoundedRectangle(cornerRadius: corner, style: .continuous)
        let shadow = borderless ? 0 : SheetMix.ramp(flight.form * (1 - flight.head), from: 0.4, to: 1) * 0.4
        let left = r.minX
        let width = r.width
        let screen = geo.full.width
        // Only the open, framed cover steps back: in the mini player, the head row and edge to edge it keeps its size.
        let open = borderless ? 0 : SheetMix.ramp(flight.form * (1 - flight.head), from: 0.6, to: 1)
        let pauseScale = 1 - (1 - Self.pausedScale) * (playing ? 0 : 1) * open
        SongCarousel(value: song, step: step, spacing: geo.full.width / scale,
                     probe: { offsets in SheetProbe.carousel(offsets: offsets.map { $0 * scale }, left: left, width: width, screen: screen) },
                     isEmpty: { $0.image == nil }) { c in
            SheetCover(image: c.image)
                .frame(width: big.width, height: big.height)
                .clipShape(shape)
                // Borderless: the lower third runs softly into the ground (the mask only changes with `melt`).
                .mask {
                    LinearGradient(stops: [.init(color: .black, location: 0),   // token-lint: allow soft melt of the borderless cover
                                           .init(color: .black, location: 0.62),   // token-lint: allow soft melt of the borderless cover
                                           .init(color: .black.opacity(1 - melt), location: 1)],   // token-lint: allow soft melt of the borderless cover
                                   startPoint: .top, endPoint: .bottom)
                }
                .overlay { shape.strokeBorder(Color(token: Pal.musicCoverEdge), lineWidth: borderless ? 0 : CGFloat(Tok.musicCoverEdgeWidth) / scale) }
                // The shadow has a fixed colour and only its layer fades: a shadow whose colour changes every frame is
                // blurred again every frame.
                .background {
                    shape.fill(Color.black)   // token-lint: allow shadow caster, hidden by the cover
                        .shadow(color: Color.black.opacity(0.4), radius: Self.shadowRadius, y: Self.shadowY)   // token-lint: allow shadow colour
                        .opacity(shadow / 0.4)
                }
        }
        .scaleEffect(pauseScale)
        .animation(Theme.motionReduced ? nil : Self.pauseSpring, value: playing)
        .frame(width: big.width, height: big.height)
        .scaleEffect(scale, anchor: .topLeading)
        .offset(x: r.minX, y: r.minY)
    }
}

/// A cover picture, or a quiet surface while there is none.
struct SheetCover: View {
    let image: UIImage?

    var body: some View {
        Group {
            if let image {
                Image(uiImage: image).resizable().scaledToFill()
            } else {
                Theme.area
            }
        }
        .accessibilityHidden(true)
    }
}

/// **Opacity by path, frame by frame** (the old `Wegdeckung`): a `body` only sees the target, so an opacity
/// read there would run linearly over the whole spring. This gets every in-between value.
nonisolated struct SheetPathOpacity: ViewModifier, Animatable {
    var flight: SheetFlight
    let from: CGFloat
    let to: CGFloat

    var animatableData: SheetFlight.PathData {
        get { flight.pathData }
        set { flight.pathData = newValue }
    }

    @MainActor func body(content: Content) -> some View {
        content.opacity(Theme.motionReduced ? 1 : SheetMix.ramp(flight.path, from: from, to: to))
    }
}

/// **The area that catches** a running spring: exactly the card, frame by frame where it is drawn, in the
/// layout (not only moved), so the grab hits what is seen.
nonisolated struct SheetCatchArea: ViewModifier, Animatable {
    var flight: SheetFlight
    let geo: SheetGeometry

    var animatableData: SheetFlight.PathData {
        get { flight.pathData }
        set { flight.pathData = newValue }
    }

    @MainActor func body(content: Content) -> some View {
        let card = flight.cardRect(mini: geo.mini, full: geo.full)
        content
            .frame(width: max(card.width, 1), height: max(card.height, 1))
            .contentShape(Rectangle())
            .offset(x: card.minX, y: card.minY)
    }
}

/// **The sheet's own opacity** (the cross-fade under Reduced Motion). Animatable so the probe sees each frame.
nonisolated struct SheetFade: ViewModifier, Animatable {
    var visible: CGFloat

    var animatableData: CGFloat {
        get { visible }
        set { visible = newValue }
    }

    @MainActor func body(content: Content) -> some View {
        let _ = SheetProbe.fade(visible)
        content.opacity(visible)
    }
}

/// **The real mini player steps back while the card stands in its place**: hard, in one frame, never
/// faded. Hung on the share it would fade in over the whole close spring while the card fades out above it
/// (old app: both at 50 %, everything twice). The value is animatable only so the probe sees what is
/// really applied each frame.
nonisolated struct SheetPillPlace: ViewModifier, Animatable {
    var visible: CGFloat

    var animatableData: CGFloat {
        get { visible }
        set { visible = newValue }
    }

    @MainActor func body(content: Content) -> some View {
        let _ = SheetProbe.pill(visible)
        content.opacity(visible)
    }
}


#if DEBUG
/// DEBUG measuring aid (`-SheetCut wash,blur,shadow,mask,fade,content`): leaves a part out of the flight to see what it costs.
enum SheetCut {
    private static let names: Set<String> = Set((UserDefaults.standard.string(forKey: "SheetCut") ?? "").split(separator: ",").map(String.init))
    static func on(_ name: String) -> Bool { names.contains(name) }
}
#else
enum SheetCut { @inline(__always) static func on(_ name: String) -> Bool { false } }
#endif
