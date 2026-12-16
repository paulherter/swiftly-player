import SwiftUI
import SwiftlyCore
import SwiftlyDesign

/// Measures of the touch guide: all from the generated design tokens (`size.guide-*`), one set for iPhone and iPad.
enum LiveGuideSpec {
    static let row = CGFloat(SwiftlyDesignTokens.Touch.sizeGuideRow)
    static let column = CGFloat(SwiftlyDesignTokens.Touch.sizeGuideChannelColumn)
    static let ruler = CGFloat(SwiftlyDesignTokens.Touch.sizeGuideRuler)
    /// The guide's own coordinate space (its scroll view's frame), where the ruler's drawn top is read.
    static let space = "LiveGuide"
    static let perMinute = CGFloat(SwiftlyDesignTokens.Touch.sizeGuidePointsPerMinute)
    static let nowLine = CGFloat(SwiftlyDesignTokens.Touch.sizeNowLine)
    static let gap: CGFloat = 4
    /// The longest stretch drawn as one cell, in minutes.
    static let segmentMinutes = 120
    /// Portrait guide (design "Hochformat B"): per channel a label line (logo, name) over a row of programme tiles.
    static let portraitLabel = SwiftlyTokens.Size.guidePortraitChannel
    static let portraitTile = SwiftlyTokens.Size.guidePortraitRow
    static let portraitGap = SwiftlyTokens.Spacing.sm
    /// Narrowest text area (points) a tile still shows words in; below it the tile stays empty rather than showing "De…".
    static let minText: CGFloat = 56
    /// A title that does not fit in full is only cut (with an ellipsis) from this width on; narrower tiles stay empty, not "Tagess…".
    static let minCutText: CGFloat = 100
    /// Widest a cut (ellipsised) title is drawn, so it still has room to slide inside a tile that reaches past the screen's edge.
    static let cutText: CGFloat = 120
    /// Room one ruler label ("20:30") needs; a sticking label gives way when the next tick comes closer than this.
    static let tickLabel: CGFloat = 44
    static let tickTop: CGFloat = 6
}

/// **The guide grid (iPhone landscape and portrait, iPad).** One scroll view in both directions. The rows sit in a lazy stack
/// (only the rows on screen exist); the ruler is its pinned header. Everything that sticks while scrolling (channel column,
/// channel label, titles, ruler labels) moves by a `visualEffect` that reads the scroll position at draw time: a scroll step
/// rebuilds no view. Cells and their words come from the core (`LiveGuideVm.rows`); a tap does what the core says (`activate`).
struct LiveGuideGrid: View {
    let store: LiveStore
    var showDetail: (LiveCellDetail) -> Void
    var showChannel: (String) -> Void
    /// Portrait: no channel column; each channel's label line sticks to the left edge above its tiles.
    var portrait = false
    /// Wide pages (iPad) keep the wide page margin at the left, like the chips and the neighbour pages above the grid.
    @Environment(\.wide) private var wide
    @State private var position = ScrollPosition()
    /// The scroll view's content insets: the page's header (top) and the notch sides (leading/trailing). Everything that
    /// sticks to the visible edge sticks to the inset edge, not the raw viewport edge. Changes once, after the first layout.
    @State private var inset = EdgeInsets()
    /// Which stretch of the day (`LiveGuideGeometry.edgeSpan` wide) the visible left edge is in: only tiles near it need to slide their titles.
    @State private var edge = GuideEdge()
    /// Where the pinned ruler is drawn (top edge, in the guide's own space): the hard edge rows are cut at once they run under it.
    @State private var rulerTop: CGFloat = 0
    /// Whether the now line is on screen; the scroll geometry reports only when it flips.
    @State private var nowVisible = true
    /// Rows run under the pinned ruler (the grid is scrolled down); only then the ruler needs a ground of its own.
    @State private var rowsUnder = false
    /// Where the pinned ruler is drawn (top edge, in the guide's own space): the hard edge rows are cut at once they run under it.
    /// Dynamic Type factor of the guide's words. All of them are 12-13 pt type tokens, which `Font.swiftly` scales relative to
    /// `.footnote`; row heights, the ruler and the channel column grow by the same factor so no word clips. The time axis
    /// (`perMinute`) stays: a programme's width is its duration, so a short one wraps or cuts its title instead.
    @ScaledMetric(relativeTo: .footnote) private var scale: CGFloat = 1

    /// Width of the channel column (none in portrait: the label line carries the channel).
    private var col: CGFloat { LiveGuideGeometry.column(portrait: portrait, scale: scale) }
    private var minutes: Int {
        guard let w = store.window?.window else { return 0 }
        return Int((w.end - w.origin) / 60_000)
    }
    private var nowMinute: Int {
        guard let w = store.window?.window else { return 0 }
        return Int((w.now - w.origin) / 60_000)
    }
    private var nowX: CGFloat { CGFloat(nowMinute) * LiveGuideSpec.perMinute }
    private var contentWidth: CGFloat { col + CGFloat(minutes) * LiveGuideSpec.perMinute }
    private var geometry: LiveGuideGeometry {
        LiveGuideGeometry(portrait: portrait, nowX: nowX, contentWidth: contentWidth, leading: inset.leading,
                          tz: Int64(store.window?.window.tzOffsetMin ?? 0), scale: scale, edge: edge)
    }

    var body: some View {
        #if DEBUG
        let _ = { LiveGridProbe.bodies += 1 }()
        #endif
        let geo = geometry
        let col = col, nowX = nowX
        // "Jetzt" floats at the bottom edge so it never covers the ruler's labels.
        ZStack(alignment: .bottomTrailing) {
            ScrollView([.horizontal, .vertical], showsIndicators: false) {
                // Rows, the channel layer and the ruler are three layers of one content. The rows lazy; the channel column (or the
                // portrait labels) and the ruler each move by ONE effect for all rows (an effect per row made every sideways step
                // re-evaluate the whole wide row).
                ZStack(alignment: .topLeading) {
                    LazyVStack(alignment: .leading, spacing: 0) {
                        Color.clear.frame(width: 1, height: geo.ruler)
                        ForEach(0..<store.guideRows.count, id: \.self) { index in
                            LiveGuideChannelLine(row: store.guideRows[index], index: index,
                                             channel: index < store.channelRows.count ? store.channelRows[index] : nil,
                                             geo: geo, store: store, showDetail: showDetail, showChannel: showChannel)
                        }
                    }
                    LiveGuideChannelLayer(store: store, geo: geo, showDetail: showDetail, showChannel: showChannel)
                    LiveGuideRuler(ticks: store.ruler, nowText: geo.clock(store.window?.window.now ?? 0), geo: geo, covered: rowsUnder)
                        // Pinned at the top of the visible grid (the scroll view's space starts under the page header): one effect lifts the whole bar
                        // while rows run under it.
                        .visualEffect { content, proxy in
                            content.offset(y: max(0, -proxy.frame(in: .scrollView).minY))
                        }
                        // The effect moves the drawing, not the layout frame: the pinned top is the layout top minus the scroll view's
                        // own reading of it (the same wherever the content is scrolled to).
                        .onGeometryChange(for: CGFloat.self) {
                            $0.frame(in: .named(LiveGuideSpec.space)).minY - $0.frame(in: .scrollView).minY
                        } action: { rulerTop = $0 }
                        .zIndex(2)
                }
                .frame(width: contentWidth, alignment: .topLeading)
                .background { GuideAxisLock() }
            }
            .scrollPosition($position)
            // The insets arrive after the first layout; the first scroll position is set again against them.
            .onScrollGeometryChange(for: EdgeInsets.self) { $0.contentInsets } action: { _, new in
                inset = new
                alignToNow()
            }
            .onScrollGeometryChange(for: Int.self) { [col] scroll in
                Int(((scroll.contentOffset.x + scroll.contentInsets.leading + col) / LiveGuideGeometry.edgeSpan).rounded(.down))
            } action: { _, new in if new != edge.bucket { edge.bucket = new } }
            .onScrollGeometryChange(for: Bool.self) { scroll in
                let left = scroll.contentOffset.x + scroll.contentInsets.leading
                return nowX >= left && nowX <= left + scroll.containerSize.width - col
            } action: { _, new in if new != nowVisible { nowVisible = new } }
            .onScrollGeometryChange(for: Bool.self) { $0.contentOffset.y + $0.contentInsets.top > 0.5 } action: { _, new in
                if new != rowsUnder { rowsUnder = new }
            }
            #if DEBUG
            .onScrollGeometryChange(for: String.self) {
                "container \($0.containerSize) content \($0.contentSize) offset \($0.contentOffset) insets \($0.contentInsets) visible \($0.visibleRect)"
            } action: { _, new in
                if ProcessInfo.processInfo.arguments.contains("-SwiftlyLiveMeasure") { print("[LiveMeasure] grid rows \(store.guideRows.count) \(new)") }
            }
            #endif
            .swiftlyRefreshable { store.refreshAll() }
            // A hard edge at the ruler: once rows run under the pinned ruler, nothing of the grid draws above it, the
            // way a TV guide's time bar cuts its rows. The edge is where the pinned ruler is drawn (measured, not the content inset:
            // the pinned header sits above that inset). At rest (and while pulling to refresh) nothing is cut.
            .clipShape(TopCut(top: rowsUnder ? rulerTop : 0))
            // Portrait: the same side margin as the neighbour pages, so no cell or the "now" pill runs to the screen's edge.
            // The margin is a content margin, not padding around the scroll view: cells slide out under the screen's edge
            // instead of being cut off at a hard line inside it.
            .contentMargins(.horizontal, portrait ? Theme.margin(wide: false) : 0, for: .scrollContent)
            .padding(.leading, !portrait && wide ? Theme.margin(wide: true) : 0)
            #if DEBUG
            // Proof hook: `-SwiftlyLiveScroll <points>` scrolls the guide down by that much (the glass header and the ruler's ground show).
            .onReceive(NotificationCenter.default.publisher(for: Notification.Name("SwiftlyLiveScrollList"))) { note in
                if let y = note.object as? Double { position.scrollTo(point: CGPoint(x: max(0, nowX - geometry.nowLead) - inset.leading, y: y - inset.top)) }
            }
            #endif
            Group {
            if !nowVisible {
                Button { withAnimation(SwiftlyMotion.resolve(SwiftlyMotion.leap, reduceMotion: Theme.motionReduced)) { position.scrollTo(x: max(0, nowX - geo.nowLead)) }; store.jumpToNow() } label: {
                    Text("Jetzt").font(.swiftly(SwiftlyTokens.TypeScale.labelActionSmall)).padding(.horizontal, SwiftlyTokens.Spacing.md).padding(.vertical, SwiftlyTokens.Spacing.sm)
                        .background(Theme.raised, in: Capsule()).foregroundStyle(Theme.font)
                        .frame(minHeight: SwiftlyTokens.Size.controlHeight)
                        .contentShape(Capsule())
                }
                .buttonStyle(SwiftlyPressStyle(.standard))
                .accessibilityHint(Text("Springt zur aktuellen Zeit"))
                .padding(SwiftlyTokens.Spacing.md).zIndex(5)
                .transition(SwiftlyMotion.appear(reduceMotion: Theme.motionReduced, anchor: .bottomTrailing))
            }
            }
            .swiftlyAnimation(SwiftlyMotion.quick, value: nowVisible)
        }
        .coordinateSpace(.named(LiveGuideSpec.space))
        .onAppear { alignToNow(); #if DEBUG
            LiveGridProbe.startIfAsked()
            #endif
        }
        .onChange(of: minutes) { _, _ in alignToNow() }
    }

    /// Rest position: the now line just right of the channel column, the first row right under the ruler.
    /// `scrollTo(x:)` alone left y at 0 while the header inset pushes the rest offset to `-inset.top`, so the first rows
    /// lay under the chips and the ruler stuck to the screen's top edge (Live TV landscape, r9).
    private func alignToNow() {
        position.scrollTo(point: CGPoint(x: max(0, nowX - geometry.nowLead) - inset.leading, y: -inset.top))
    }
}

/// What every part of the guide shares: orientation, the now line, the content width and the leading inset.
struct LiveGuideGeometry: Equatable {
    var portrait: Bool
    var nowX: CGFloat
    var contentWidth: CGFloat
    var leading: CGFloat
    var tz: Int64
    /// Dynamic Type factor of the guide's words (1 at the default size), see `LiveGuideGrid.scale`.
    var scale: CGFloat = 1
    /// Where the visible left edge is (see `GuideEdge`); a reference, so a change touches only the parts that read it.
    var edge = GuideEdge()
    static let edgeSpan: CGFloat = 600
    var col: CGFloat { Self.column(portrait: portrait, scale: scale) }
    /// How far right of the visible left edge the now line rests: the portrait guide leaves room for the "now" pill inside its side margin.
    var nowLead: CGFloat { portrait ? 56 : SwiftlyTokens.Spacing.guideNowLead }
    /// The channel column grows with the words up to `guideColumnMaxScale`; past it the name wraps onto a second line.
    static func column(portrait: Bool, scale: CGFloat) -> CGFloat {
        portrait ? 0 : LiveGuideSpec.column * min(max(1, scale), SwiftlyTokens.State.guideColumnMaxScale)
    }
    /// Height of one channel row and the vertical gap below it.
    var rowH: CGFloat { labelH + tileH }
    var rowGap: CGFloat { portrait ? LiveGuideSpec.portraitGap : LiveGuideSpec.gap }
    /// Height and top of the programme tiles inside a row.
    var tileH: CGFloat { (portrait ? LiveGuideSpec.portraitTile : LiveGuideSpec.row) * max(1, scale) }
    var tileTop: CGFloat { labelH }
    /// Height of the portrait label line (logo, name, number); none in landscape.
    var labelH: CGFloat { portrait ? LiveGuideSpec.portraitLabel * max(1, scale) : 0 }
    /// Height of the ruler and the room its labels take.
    var ruler: CGFloat { LiveGuideSpec.ruler * max(1, scale) }
    var tickLabel: CGFloat { LiveGuideSpec.tickLabel * max(1, scale) }
    var tickTop: CGFloat { LiveGuideSpec.tickTop * max(1, scale) }
    /// Widest a cut title is drawn; it holds as many letters at every text size.
    var cutText: CGFloat { LiveGuideSpec.cutText * max(1, scale) }
    /// Local clock text `HH:mm` of a time in milliseconds, in the guide's zone.
    func clock(_ ms: Int64) -> String {
        let minuteOfDay = Int((((ms / 60_000 + tz) % 1440) + 1440) % 1440)
        return String(format: "%02d:%02d", minuteOfDay / 60, minuteOfDay % 60)
    }
}

/// The grid's bounds minus a band at the top: the page header's room, where rows that ran under the ruler must not show.
private struct TopCut: Shape {
    var top: CGFloat
    func path(in rect: CGRect) -> Path {
        Path(CGRect(x: rect.minX, y: rect.minY + max(0, top), width: rect.width, height: max(0, rect.height - top)))
    }
}

/// The ruler: the lazy stack's pinned header, so it stays under the page header while the rows scroll. Its labels stick to the
/// grid's left edge by a draw-time effect.
private struct LiveGuideRuler: View {
    let ticks: [LiveRulerTick]
    let nowText: String
    let geo: LiveGuideGeometry
    /// Rows run under the ruler: it stands on the page ground. At rest it is clear, so the page's top glow runs on behind it
    /// like on Start (a ground band there cut the glow off under the chips).
    var covered = false

    var body: some View {
        let col = geo.col, nowX = geo.nowX, portrait = geo.portrait, leading = geo.leading
        let tickLabel = geo.tickLabel, ruler = geo.ruler
        let pillX = col + nowX + LiveGuideSpec.nowLine / 2
        ZStack(alignment: .topLeading) {
            // Lazy along the day: only the labels near the screen exist (a day of ticks all drew every scroll frame before).
            LazyHStack(alignment: .top, spacing: 0) {
                ForEach(0..<ticks.count, id: \.self) { i in
                    let tickX = col + CGFloat(ticks[i].minute) * LiveGuideSpec.perMinute
                    let prevEnd = i == 0 ? 0 : col + CGFloat(ticks[i - 1].minute) * LiveGuideSpec.perMinute + 4 + tickLabel
                    let nextX = i + 1 < ticks.count ? col + CGFloat(ticks[i + 1].minute) * LiveGuideSpec.perMinute : .infinity
                    Text(ticks[i].label)
                        .font(.swiftly(SwiftlyTokens.TypeScale.captionSmall)).monospacedDigit().foregroundStyle(SwiftlyTokens.Colors.textTertiary.color)
                        .lineLimit(1).fixedSize()
                        .frame(width: tickLabel, alignment: .leading)
                        .visualEffect { content, proxy in
                            // A label never sits cut at the grid's left edge: past the edge it sticks there in full until the next
                            // tick comes too close, otherwise it is hidden. In portrait the now pill owns its stretch of the ruler.
                            let pinX = tickX + 4 - proxy.frame(in: .scrollView).minX + leading
                            let edge = pinX + col
                            let labelX = max(tickX, edge)
                            let pillHalf = tickLabel / 2 + SwiftlyTokens.Spacing.sm
                            // Both hand-overs fade over `guideFadeSpan` points of scrolling instead of switching in one frame
                            // (the labels blinked in and out while the finger moved: „Kopfschmerz“).
                            let span = SwiftlyTokens.Size.guideFadeSpan
                            let labelFade = tickX >= edge ? 1 : min(max((nextX - edge - tickLabel) / span, 0), 1)
                            let pillDistance = max(pillX - pillHalf - (labelX + tickLabel), labelX - (pillX + pillHalf))
                            let pillFade = min(max(pillDistance / span, 0), 1)
                            return content.offset(x: labelX - tickX).opacity(labelFade * pillFade)
                        }
                        .padding(.leading, max(0, tickX + SwiftlyTokens.Spacing.xs - prevEnd))
                        .padding(.top, geo.tickTop)
                }
            }
            Rectangle().fill(Theme.accent).frame(width: LiveGuideSpec.nowLine, height: ruler)
                .alignmentGuide(.leading) { _ in -(col + nowX) }
            do {
                Text(verbatim: nowText)
                    .font(.swiftly(SwiftlyTokens.TypeScale.captionSmall)).monospacedDigit()
                    .foregroundStyle(SwiftlyTokens.Colors.textOnAccent.color)
                    .padding(.horizontal, SwiftlyTokens.Spacing.sm)
                    .frame(height: ruler - SwiftlyTokens.Spacing.sm)
                    .background(Theme.accent, in: Capsule())
                    .fixedSize()
                    .alignmentGuide(.leading) { $0.width / 2 - pillX }
                    .alignmentGuide(.top) { _ in -SwiftlyTokens.Spacing.xs }
                    .allowsHitTesting(false)
            }
        }
        .frame(width: geo.contentWidth, height: ruler, alignment: .topLeading)
        .clipped()
        // Sideways the bar runs to the screen's edge, under the notch side, like the tiles do.
        .background(alignment: .leading) {
            Theme.reason.padding(.leading, -leading).opacity(covered ? 1 : 0)
                .swiftlyAnimation(SwiftlyMotion.quick, value: covered)
        }
    }
}

/// The channel column (landscape) or the channel label lines (portrait) of every row, as one layer above the rows. It sticks to the
/// visible left edge by one effect; each row's cell sits at its row's height.
private struct LiveGuideChannelLayer: View {
    let store: LiveStore
    let geo: LiveGuideGeometry
    var showDetail: (LiveCellDetail) -> Void
    var showChannel: (String) -> Void

    var body: some View {
        let leading = geo.leading, portrait = geo.portrait
        LazyVStack(alignment: .leading, spacing: 0) {
            ForEach(0..<store.channelRows.count, id: \.self) { index in
                cell(store.channelRows[index])
                    .frame(height: geo.rowH + geo.rowGap, alignment: .topLeading)
            }
        }
        .padding(.top, geo.ruler)
        .visualEffect { content, proxy in
            content.offset(x: max(0, leading - proxy.frame(in: .scrollView).minX) + (portrait ? Theme.margin(wide: false) : 0))
        }
    }

    @ViewBuilder private func cell(_ channel: LiveChannelRow) -> some View {
        let col = geo.col, leading = geo.leading
            if geo.portrait {
                HStack(spacing: SwiftlyTokens.Spacing.sm) {
                    LiveLogoImage(channel: channel.channel, serverURL: nil, width: 36, height: 20)
                    Text(channel.channel.name).font(.swiftly(SwiftlyTokens.TypeScale.labelTile)).foregroundStyle(Theme.font)
                        .lineLimit(1).truncationMode(.tail)
                    Text(channel.channel.number).font(.swiftly(SwiftlyTokens.TypeScale.captionSmall)).foregroundStyle(SwiftlyTokens.Colors.textTertiary.color)
                        .monospacedDigit().lineLimit(1)
                }
                .padding(.trailing, SwiftlyTokens.Spacing.xs)
                .frame(height: geo.labelH)
                .modifier(LiveTapButton(dim: true) { showChannel(channel.channel.id) })
                .swiftlyContextMenu { LiveChannelActions(store: store, row: channel, info: showDetail, program: showChannel) }
                .zIndex(2)
                .accessibilityLabel(channel.label)
            } else {
                HStack(spacing: SwiftlyTokens.Spacing.xs) {
                    LiveLogoImage(channel: channel.channel, serverURL: nil, width: 32, height: 24)
                    VStack(alignment: .leading, spacing: 0) {
                        Text(channel.channel.number).font(.swiftly(SwiftlyTokens.TypeScale.captionSmall)).foregroundStyle(SwiftlyTokens.Colors.textTertiary.color)
                            .monospacedDigit().lineLimit(1).fixedSize(horizontal: true, vertical: false)
                        // The column grows only so far with the text size (`guideColumnMaxScale`); a longer name then
                        // takes a second line, which the scaled row has room for.
                        Text(channel.channel.name).font(.swiftly(SwiftlyTokens.TypeScale.captionMedium)).foregroundStyle(Theme.font)
                            .lineLimit(2).minimumScaleFactor(0.8).truncationMode(.tail)
                    }
                    Spacer(minLength: 0)
                }
                .padding(.horizontal, SwiftlyTokens.Spacing.xs)
                .frame(width: col, height: geo.rowH)
                .background(alignment: .leading) { Theme.reason.padding(.leading, -leading) }
                // The Mac: a click on the channel tunes it, as in every TV guide (Pruefer Mac 103); its programme page is
                // in the context menu below.
                .modifier(LiveTapButton(dim: true) {
                    #if targetEnvironment(macCatalyst)
                    store.select(channel.channel.id)
                    #else
                    showChannel(channel.channel.id)
                    #endif
                })
                .swiftlyContextMenu { LiveChannelActions(store: store, row: channel, info: showDetail, program: showChannel) }
                .zIndex(2)
                .accessibilityLabel(channel.label)
            }
    }
}

/// One channel row: its programme tiles, the channel column or label (sticking left) and a piece of the now line.
private struct LiveGuideChannelLine: View {
    let row: LiveGuideRow
    let index: Int
    let channel: LiveChannelRow?
    let geo: LiveGuideGeometry
    let store: LiveStore
    var showDetail: (LiveCellDetail) -> Void
    var showChannel: (String) -> Void

    var body: some View {
        #if DEBUG
        let _ = { LiveGridProbe.cells += 1 }()
        #endif
        let col = geo.col, leading = geo.leading
        // A long stretch (a gap of hours, a day-long programme) is drawn as several round cells, never one strip whose rounded
        // ends are far off screen (Prüfer #144: „Keine Daten“ on one channel looked flat and angular, on others round).
        let segments: [(cell: Int, from: Int, to: Int, first: Bool)] = row.cells.indices.flatMap { i -> [(cell: Int, from: Int, to: Int, first: Bool)] in
            let start = Int(row.cells[i].startMin), end = Int(row.cells[i].endMin)
            guard end > start else { return [(i, start, end, true)] }
            return stride(from: start, to: end, by: LiveGuideSpec.segmentMinutes).map { (i, $0, min($0 + LiveGuideSpec.segmentMinutes, end), $0 == start) }
        }
        ZStack(alignment: .topLeading) {
            // Lazy along the day too: only the tiles near the screen exist. Each item carries the space before it.
            LazyHStack(alignment: .top, spacing: 0) {
                ForEach(0..<segments.count, id: \.self) { n in
                    let seg = segments[n]
                    let cell = row.cells[seg.cell]
                    let x = col + CGFloat(seg.from) * LiveGuideSpec.perMinute
                    let before = n == 0 ? x : x - (col + CGFloat(segments[n - 1].to) * LiveGuideSpec.perMinute)
                    tile(cell, cell: seg.cell, from: seg.from, to: seg.to, first: seg.first)
                        .padding(.leading, max(0, before)).padding(.trailing, LiveGuideSpec.gap)
                        .padding(.top, geo.tileTop)
                }
            }
            // The now line crosses every row (the gap below included), over the tiles.
            // Quieter than its head in the ruler: one strong accent mark per screen, not a bright bar through every row.
            Rectangle().fill(Theme.accent.opacity(SwiftlyTokens.State.guideNowLineRowAlpha))
                .frame(width: LiveGuideSpec.nowLine, height: geo.rowH + geo.rowGap)
                .alignmentGuide(.leading) { _ in -(col + geo.nowX) }
                .zIndex(1).allowsHitTesting(false)
        }
        .frame(width: geo.contentWidth, height: geo.rowH + geo.rowGap, alignment: .topLeading)
    }

    private func tile(_ cell: LiveGuideCell, cell cellIndex: Int, from: Int, to: Int, first: Bool) -> some View {
        let x = geo.col + CGFloat(from) * LiveGuideSpec.perMinute
        let width = max(0, CGFloat(to - from) * LiveGuideSpec.perMinute - LiveGuideSpec.gap)
        var isGap = false
        if case .gap = cell.kind { isGap = true }
        // The now line crosses the running cell: its text starts right of the line, unless that leaves too little room.
        let lineClear = x + width - (geo.col + geo.nowX) > 60 && cell.airing && x <= geo.col + geo.nowX
            ? geo.col + geo.nowX - x + LiveGuideSpec.nowLine + 6 : 0
        let lead = max(8, lineClear)
        // The words own a box of fixed size; while the tile reaches past the left edge the words slide inside the tile (draw-time
        // effect), so the title stays in view and never jumps in size.
        let room = max(0, width - lead - 6)
        let boxWidth = min(room, 320)
        // Where the visible part of this tile ends at rest (now line 20 pt right of the channel column): the running tile
        // must show its title there, however short it is.
        let restVisible = x + width - (geo.col + geo.nowX - geo.nowLead)
        let runningShort = cell.airing && !isGap && restVisible < LiveGuideSpec.minText + 8 + lead
        // A tile too narrow for a full title shows it trimmed with an ellipsis (a lone "…" when even that does not fit).
        let narrow = room < LiveGuideSpec.minText || runningShort
        let narrowBox = runningShort ? max(18, min(width - 8, restVisible - 12)) : max(0, width - 10)
        let showText = (room >= LiveGuideSpec.minText || narrowBox >= 12) && (first || isGap) && (!runningShort || narrowBox >= 40)
        // Portrait tiles carry a second line: the time left on the running one, the time range on the later ones.
        let sub: String? = geo.portrait && !isGap
            ? (cell.airing ? channel?.remainingText : "\(cell.startText)\u{2013}\(geo.clock(cell.end))") : nil
        // One contrast ladder (Apple TV's and Plex's guides): what runs now in primary, later titles one step down,
        // times, numbers and "no data" on the tertiary step.
        let titleColor = isGap ? SwiftlyTokens.Colors.textTertiary.color : cell.airing ? Theme.font : SwiftlyTokens.Colors.textSecondary.color
        let words = VStack(alignment: .leading, spacing: 0) {
            Text(isGap ? String(localized: "Keine Daten") : cell.title)
                .font(.swiftly(SwiftlyTokens.TypeScale.captionDefault))
                .foregroundStyle(titleColor)
            if let sub {
                Text(verbatim: sub).font(.swiftly(SwiftlyTokens.TypeScale.captionSmall))
                    .foregroundStyle(SwiftlyTokens.Colors.textTertiary.color).monospacedDigit()
            }
        }
        let tileH = geo.tileH, leading = geo.leading, col = geo.col
                return ZStack(alignment: .topLeading) {
            // Three grounds: running, later, and a faint one where the server has no data (a gap is no programme).
            RoundedRectangle(cornerRadius: Theme.corner, style: .continuous)
                .fill(Theme.area.opacity(isGap ? SwiftlyTokens.State.guideGapFillAlpha : cell.airing ? 1 : SwiftlyTokens.State.guideLaterFillAlpha))
            if showText && narrow {
                Text(isGap ? "\u{2026}" : cell.title)
                    .font(.swiftly(SwiftlyTokens.TypeScale.captionDefault))
                    .foregroundStyle(titleColor)
                    .lineLimit(1).truncationMode(.tail)
                    .frame(width: narrowBox, height: tileH, alignment: .leading)
                    .stickyNear(geo.edge, x: x, width: width) { content, proxy in
                        // The running tile's title floats from the visible left edge, as long as the tile has room for it.
                        let want = leading + col + 4 - proxy.frame(in: .scrollView).minX
                        return content.offset(x: runningShort ? min(max(0, want), max(0, width - 4 - narrowBox - 4)) : 0)
                    }
                    .alignmentGuide(.leading) { _ in runningShort ? -4 : -5 }
            } else if showText {
                // A title shows in full; cut with an ellipsis only where enough of it stays readable.
                // The effect sits on the words themselves: `proxy.size` is the width they really take, so the slide ends where
                // the words' own right edge meets the tile's (a fixed 320 box slid the short words out of view, r9: blank tiles).
                ViewThatFits(in: .horizontal) {
                    words.lineLimit(1).fixedSize()
                    if boxWidth >= LiveGuideSpec.minCutText {
                        // A cut title is no wider than `cutText`: a box as wide as the whole tile could not slide, and the
                        // words of a tile reaching past the screen's edge stood outside the screen.
                        words.lineLimit(boxWidth < 140 || sub != nil ? 1 : 2).truncationMode(.tail)
                            .frame(maxWidth: min(boxWidth, geo.cutText), alignment: .leading)
                    }
                    Color.clear.frame(width: 0, height: 0)
                }
                .stickyNear(geo.edge, x: x, width: width) { content, proxy in
                    let minX = proxy.frame(in: .scrollView).minX
                    let want = leading + col + 8 - minX
                    let slide = max(0, room - proxy.size.width)
                    // Only a sliver of the tile is left on screen: its words go with it instead of showing a stray "Min.".
                    let visible = minX - lead + width - (leading + col)
                    // Fades out over `guideFadeSpan` instead of vanishing in one frame (names blinked while scrolling).
                    // The words fade out when less of the tile is left than THEY need, not than the narrowest title: before, a title
                    // 85 pt wide stayed fully opaque and cut ("toon 16") until only 68 pt of its tile were left (Prüfer #144).
                    let fade = min(max((visible - proxy.size.width - 8) / SwiftlyTokens.Size.guideFadeSpan + 1, 0), 1)
                    return content.offset(x: min(max(0, want), slide)).opacity(fade)
                }
                .frame(width: boxWidth, height: tileH, alignment: .leading)
                .alignmentGuide(.leading) { _ in -lead }
            }
        }
        .frame(width: width, height: tileH, alignment: .topLeading)
        .clipShape(RoundedRectangle(cornerRadius: Theme.corner, style: .continuous))
        .contentShape(Rectangle())
        .modifier(LiveTapButton(dim: false) {
            switch store.activate(row: UInt32(index), cell: UInt32(cellIndex)) {
            case .tune(let id): store.select(id)
            case .detail(let detail): showDetail(detail)
            case .nothing: break
            }
        })
        .accessibilityLabel(cell.label)
        .accessibilityHidden(!first)
    }
}


/// A tappable guide part as a real button (VoiceOver trait). Programme cells shrink a little when pressed; full-width channel rows only dim.
private struct LiveTapButton: ViewModifier {
    let dim: Bool
    let action: () -> Void
    func body(content: Content) -> some View {
        let button = Button(action: action) { content.contentShape(Rectangle()) }
        if dim { button.buttonStyle(SwiftlyWashPressStyle(.dim)) } else { button.buttonStyle(SwiftlyPressStyle(.mini)) }
    }
}

/// **One axis per gesture, hard ends at the sides.** The guide scrolls both ways; free diagonal floating made it feel loose
/// and buggy. SwiftUI has no switch for either, so the guide's own UIScrollView gets
/// `isDirectionalLockEnabled` and no sideways bounce. The vertical bounce stays: the pull down refreshes the guide.
private struct GuideAxisLock: UIViewRepresentable {
    func makeUIView(context: Context) -> Finder { Finder() }
    func updateUIView(_ uiView: Finder, context: Context) { uiView.lock() }

    final class Finder: UIView {
        override init(frame: CGRect) {
            super.init(frame: frame)
            isUserInteractionEnabled = false
            isAccessibilityElement = false
        }
        required init?(coder: NSCoder) { fatalError() }
        override func didMoveToWindow() {
            super.didMoveToWindow()
            lock()
        }
        func lock() {
            var view = superview
            while let v = view {
                if let scroll = v as? UIScrollView {
                    scroll.isDirectionalLockEnabled = true
                    scroll.bouncesHorizontally = false
                    return
                }
                view = v.superview
            }
        }
    }
}

/// The stretch of the day the visible left edge is in. Observed by the title effects only, so crossing into the next stretch
/// re-evaluates those, not the rows.
@Observable final class GuideEdge: Equatable {
    var bucket = 0
    static func == (a: GuideEdge, b: GuideEdge) -> Bool { a === b }
}

/// A `visualEffect` only while the tile (content x and width) is near the left edge, so its title may need to slide or fade.
/// Everything else stands still and costs no effect per scroll step.
private struct StickyNear<E: VisualEffect>: ViewModifier {
    let edge: GuideEdge
    let x: CGFloat
    let width: CGFloat
    let effect: @Sendable (EmptyVisualEffect, GeometryProxy) -> E
    func body(content: Content) -> some View {
        let lo = CGFloat(edge.bucket) * LiveGuideGeometry.edgeSpan, hi = lo + LiveGuideGeometry.edgeSpan
        if x - 16 < hi && x + width + 120 > lo { content.visualEffect(effect) } else { content }
    }
}

private extension View {
    func stickyNear<E: VisualEffect>(_ edge: GuideEdge, x: CGFloat, width: CGFloat,
                                     _ effect: @escaping @Sendable (EmptyVisualEffect, GeometryProxy) -> E) -> some View {
        modifier(StickyNear(edge: edge, x: x, width: width, effect: effect))
    }
}
