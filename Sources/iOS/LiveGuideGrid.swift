import SwiftUI
import SwiftlyCore
import SwiftlyDesign

/// Measures of the touch guide: all from the generated design tokens (`size.guide-*`), one set for iPhone and iPad.
enum LiveGuideSpec {
    static let row = SwiftlyTokens.Size.guideRow
    static let column = SwiftlyTokens.Size.guideChannelColumn
    static let ruler = SwiftlyTokens.Size.guideRuler
    /// The guide's own coordinate space (its scroll view's frame), where the ruler's drawn top is read.
    static let space = "LiveGuide"
    static let perMinute = SwiftlyTokens.Size.guidePointsPerMinute
    static let nowLine = SwiftlyTokens.Size.nowLine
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
    var openDetail: (LiveCellDetail) -> Void
    var showChannel: (String) -> Void
    /// Opens "Sender bearbeiten" (the channel's menu).
    var editChannels: () -> Void
    /// Portrait: no channel column; each channel's label line sticks to the left edge above its tiles.
    var portrait = false
    /// Wide pages (iPad) keep the wide page margin at the left, like the chips and the neighbour pages above the grid.
    @Environment(\.wide) private var wide
    @State private var position = ScrollPosition()
    /// How far along the day the guide stands; read when the rows go back to the top.
    @State private var spot = ScrollSpot()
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
    /// iOS 18 only: how tall the content must at least be (`GuideFillsRoom`).
    @State private var room: CGFloat = 0
    /// Counts how often the grid came on screen: each time it says again which rows it shows (`LiveGridReport`).
    @State private var visit = 0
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
            ScrollView([.horizontal, .vertical]) {
                // Rows, the channel layer and the ruler are three layers of one content. The rows lazy; the channel column (or the
                // portrait labels) and the ruler each move by ONE effect for all rows (an effect per row made every sideways step
                // re-evaluate the whole wide row).
                ZStack(alignment: .topLeading) {
                    LazyVStack(alignment: .leading, spacing: 0) {
                        // Each row gets its data as values: one drawn again after the list got shorter must not read it by number.
                        ForEach(liveGuideLines(store.guideRows, in: store.guideRows.indices, channels: store.rowsById)) { line in
                            LiveGuideChannelLine(row: line.row, index: line.index, channel: line.channel,
                                             geo: geo, store: store, openDetail: openDetail, showChannel: showChannel)
                        }
                    }
                    // Room for the ruler as in the channel layer: as a first row of another height it put every lazily placed row
                    // off after a jump, and the names lay on the programme times (F-227).
                    .padding(.top, geo.ruler)
                    LiveGuideChannelLayer(store: store, geo: geo, openDetail: openDetail, showChannel: showChannel, editChannels: editChannels)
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
                .modifier(GuideFillsRoom(room: room))
                .background { GuideAxisLock() }
            }
            .swiftlyNoScrollBars()
            .modifier(GuideRoom(room: $room))
            .scrollPosition($position)
            .modifier(ScrollInside(position: $position, spot: spot))
            // The insets arrive after the first layout; the first scroll position is set again against them.
            .onScrollGeometryChange(for: EdgeInsets.self) { $0.contentInsets } action: { _, new in
                // Only what the rest position reads: the lower inset is the page header's to change (`HeaderComesToRest`), and
                // answering it with a scroll started the layout over again.
                guard abs(new.top - inset.top) >= 0.5 || abs(new.leading - inset.leading) >= 0.5 else { return }
                inset = new
                alignToNow()
            }
            .onScrollGeometryChange(for: GuideEdge.Place.self) { [col] scroll in
                let span = LiveGuideGeometry.edgeSpan
                return GuideEdge.Place(bucket: Int(((scroll.contentOffset.x + scroll.contentInsets.leading + col) / span).rounded(.down)),
                                       width: (scroll.visibleRect.width / span).rounded(.up) * span)
            } action: { _, new in edge.take(new) }
            .onScrollGeometryChange(for: Bool.self) { scroll in
                let left = scroll.contentOffset.x + scroll.contentInsets.leading
                return nowX >= left && nowX <= left + scroll.containerSize.width - col
            } action: { _, new in if new != nowVisible { nowVisible = new } }
            // The rows on screen: the core fetches their programmes (nothing on the page changes by this).
            .onScrollGeometryChange(for: LiveGridReport.self) { [pitch = Double(geo.rowH + geo.rowGap), total = store.guideRows.count, visit, group = store.activeGroup] scroll in
                LiveGridReport(rows: liveGridViewport(top: Double(scroll.contentOffset.y + scroll.contentInsets.top),
                                                      height: Double(scroll.containerSize.height), pitch: pitch, total: total),
                               visit: visit, group: group)
            } action: { _, now in if let rows = now.rows { store.visibleRows(rows) } }
            .onScrollGeometryChange(for: Bool.self) { $0.contentOffset.y + $0.contentInsets.top > 0.5 } action: { _, new in
                if new != rowsUnder { rowsUnder = new }
            }
            .pointerCalm()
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
        .onAppear { alignToNow(); visit += 1; #if DEBUG
            LiveGridProbe.startIfAsked()
            #endif
        }
        .onChange(of: minutes) { _, _ in alignToNow() }
        // Another group begins at its first channel; the time of day stays. The first answer (no group before) is no change.
        .onChange(of: store.activeGroup) { old, _ in
            if !old.isEmpty { position.scrollTo(point: CGPoint(x: spot.x, y: -inset.top)) }
        }
    }

    /// Rest position: the now line just right of the channel column, the first row right under the ruler.
    /// `scrollTo(x:)` alone left y at 0 while the header inset pushes the rest offset to `-inset.top`, so the first rows
    /// lay under the chips and the ruler stuck to the screen's top edge (Live TV landscape, r9).
    private func alignToNow() {
        spot.x = max(0, nowX - geometry.nowLead) - inset.leading
        position.scrollTo(point: CGPoint(x: spot.x, y: -inset.top))
    }
}

/// **Few channels stand under the header, not in the middle.** On iOS 18 (seen on 18.6) a scroll view of both directions centres content that
/// is shorter than itself (F-452: six channels 70 pt too low, two channels lower still; `defaultScrollAnchor` changed nothing). So the
/// content is at least as tall as the room it stands in. iOS 26 and later start at the top by themselves and stay as they are.
private struct GuideFillsRoom: ViewModifier {
    let room: CGFloat
    func body(content: Content) -> some View {
        if #available(iOS 26.0, *) { content } else { content.frame(minHeight: room, alignment: .topLeading) }
    }
}

/// The height between the page's header and the lower edge, where the guide stands.
private struct GuideRoom: ViewModifier {
    @Binding var room: CGFloat
    func body(content: Content) -> some View {
        if #available(iOS 26.0, *) { content } else {
            content.onGeometryChange(for: CGFloat.self) { $0.size.height } action: { room = $0 }
        }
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
    /// Short: one span more on each side is drawn (`liveGuideDrawn`), and every tile drawn costs each step of a scroll.
    static let edgeSpan: CGFloat = 300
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
            // Only the labels near the screen exist (a day of ticks all drew every scroll frame before), each at its own time.
            GuideStretches(edge: geo.edge, stretches: ticks.map { tick in
                let x = col + CGFloat(tick.minute) * LiveGuideSpec.perMinute
                return (Double(x), Double(x + tickLabel + SwiftlyTokens.Spacing.xs))
            }) { i in
                    let tickX = col + CGFloat(ticks[i].minute) * LiveGuideSpec.perMinute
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
                        .padding(.leading, max(0, tickX + SwiftlyTokens.Spacing.xs))
                        .padding(.top, geo.tickTop)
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
    var openDetail: (LiveCellDetail) -> Void
    var showChannel: (String) -> Void
    var editChannels: () -> Void

    var body: some View {
        let leading = geo.leading, portrait = geo.portrait
        LazyVStack(alignment: .leading, spacing: 0) {
            // In the order of the guide's rows, so a name never stands beside another channel's programmes.
            ForEach(Array(liveGuideColumn(store.guideRows, list: store.channelRows, channels: store.rowsById).enumerated()), id: \.offset) { _, channel in
                ZStack(alignment: .topLeading) { if let channel { cell(channel) } }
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
                .swiftlyContextMenu { LiveChannelActions(store: store, row: channel, info: openDetail, program: showChannel, edit: editChannels) }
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
                .swiftlyContextMenu { LiveChannelActions(store: store, row: channel, info: openDetail, program: showChannel, edit: editChannels) }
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
    var openDetail: (LiveCellDetail) -> Void
    var showChannel: (String) -> Void
    /// The Mac: the tiles the pointer came over last (`GuideTileTap`). A few, so the light under it can fade out behind it.
    @State private var warm: [Int] = []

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
            // Only the tiles near the screen exist, each at its own time.
            GuideStretches(edge: geo.edge, stretches: segments.map {
                (Double(col + CGFloat($0.from) * LiveGuideSpec.perMinute), Double(col + CGFloat($0.to) * LiveGuideSpec.perMinute))
            }) { n in
                let seg = segments[n]
                tile(row.cells[seg.cell], cell: seg.cell, from: seg.from, to: seg.to, first: seg.first, button: warm.contains(n))
                    .padding(.leading, max(0, col + CGFloat(seg.from) * LiveGuideSpec.perMinute))
                    .padding(.top, geo.tileTop)
            }
            // The now line crosses every row (the gap below included), over the tiles.
            // Quieter than its head in the ruler: one strong accent mark per screen, not a bright bar through every row.
            Rectangle().fill(Theme.accent.opacity(SwiftlyTokens.State.guideNowLineRowAlpha))
                .frame(width: LiveGuideSpec.nowLine, height: geo.rowH + geo.rowGap)
                .alignmentGuide(.leading) { _ in -(col + geo.nowX) }
                .zIndex(1).allowsHitTesting(false)
        }
        .frame(width: geo.contentWidth, height: geo.rowH + geo.rowGap, alignment: .topLeading)
        #if targetEnvironment(macCatalyst)
        .contentShape(Rectangle())
        .onContinuousHover { phase in
            guard case .active(let point) = phase, let n = segment(at: point, of: segments), !warm.contains(n) else { return }
            warm = warm.suffix(2) + [n]
        }
        // A click without a move of the pointer before it (the guide was scrolled under it) meets a tile that is no button yet.
        .onTapGesture { point in
            if let n = segment(at: point, of: segments) { open(cell: segments[n].cell) }
        }
        #endif
    }

    #if targetEnvironment(macCatalyst)
    /// Which stretch lies at a point of the row; none in the gaps between the tiles.
    private func segment(at point: CGPoint, of segments: [(cell: Int, from: Int, to: Int, first: Bool)]) -> Int? {
        guard point.y >= geo.tileTop, point.y <= geo.tileTop + geo.tileH else { return nil }
        let x = point.x - geo.col
        return segments.firstIndex { x >= CGFloat($0.from) * LiveGuideSpec.perMinute && x <= CGFloat($0.to) * LiveGuideSpec.perMinute - LiveGuideSpec.gap }
    }
    #endif

    private func open(cell: Int) {
        guard let place = liveGuidePlace(of: row.channelId, drawnAt: index, in: store.guideRows) else { return }
        switch store.activate(row: UInt32(place), cell: UInt32(cell)) {
        case .tune(let id): store.select(id)
        case .detail(let detail): openDetail(detail)
        case .nothing: break
        }
    }

    private func tile(_ cell: LiveGuideCell, cell cellIndex: Int, from: Int, to: Int, first: Bool, button: Bool) -> some View {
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
        // Where the visible part of this tile ends at rest (now line 20 pt right of the channel column): the running tile
        // must show its title there, however short it is.
        let restVisible = x + width - (geo.col + geo.nowX - geo.nowLead)
        // A running tile that reaches past the left edge: no wider than what shows of it, or its words are faded out at rest.
        let boxWidth = min(room, 320, cell.airing ? max(0, restVisible - 8) : .infinity)
        let runningShort = cell.airing && !isGap && restVisible < LiveGuideSpec.minText + 8 + lead
        // A tile too narrow for a full title shows it trimmed with an ellipsis (a lone "…" when even that does not fit).
        let narrow = room < LiveGuideSpec.minText
        let narrowBox = max(0, width - 10)
        let showText = (runningShort || room >= LiveGuideSpec.minText || narrowBox >= 12) && (first || isGap)
        // Portrait tiles carry a second line: the time left on the running one, the time range on the later ones.
        // The time left only from a row that shows this very programme (`LiveGuideCell.remainingText(from:)`).
        let sub: String? = geo.portrait && !isGap
            ? (cell.remainingText(from: channel) ?? "\(cell.startText)\u{2013}\(geo.clock(cell.end))") : nil
        // One contrast ladder (Apple TV's and Plex's guides): what runs now in primary, later titles one step down,
        // times, numbers and "no data" on the tertiary step.
        let titleColor = isGap ? SwiftlyTokens.Colors.textTertiary.color : cell.airing ? Theme.font : SwiftlyTokens.Colors.textSecondary.color
        let title = Text(isGap ? String(localized: "Keine Daten") : cell.title)
            .font(.swiftly(SwiftlyTokens.TypeScale.captionDefault))
            .foregroundStyle(titleColor)
        let words = VStack(alignment: .leading, spacing: 0) {
            title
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
            if showText && runningShort {
                GuideShortName(title: title, geo: geo, x: x, width: width, restVisible: restVisible)
            } else if showText && narrow {
                Text(isGap ? "\u{2026}" : cell.title)
                    .font(.swiftly(SwiftlyTokens.TypeScale.captionDefault))
                    .foregroundStyle(titleColor)
                    .lineLimit(1).truncationMode(.tail)
                    .frame(width: narrowBox, height: tileH, alignment: .leading)
                    .alignmentGuide(.leading) { _ in -5 }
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
                    // Too narrow for "Noch 17 Min.": the second line goes first, the title last. The running tile never stays empty.
                    if sub != nil { title.lineLimit(1).fixedSize() }
                    if cell.airing { title.lineLimit(1).truncationMode(.tail).frame(maxWidth: boxWidth, alignment: .leading) }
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
        .modifier(GuideTileTap(button: button) { open(cell: cellIndex) })
        .accessibilityLabel(cell.label)
        .accessibilityHidden(!first)
    }
}


/// The name of a running tile with little left. Its width is taken from what shows of the tile now (`liveGuideShortBox`): scrolled back to
/// the tile's start, a programme with a few minutes left has room for the name it lacks at rest (F-343). Only this view follows the
/// scroll position, and only while the width changes.
private struct GuideShortName: View {
    let title: Text
    let geo: LiveGuideGeometry
    let x: CGFloat
    let width: CGFloat
    let restVisible: CGFloat
    /// What shows of the tile, in whole points; `nil` before the first layout.
    @State private var visible: CGFloat?

    var body: some View {
        let edge = geo.leading + geo.col, width = width, rest = restVisible
        let box = CGFloat(liveGuideShortBox(width: Double(width), restVisible: Double(rest), visible: Double(visible ?? rest)))
        ZStack(alignment: .topLeading) {
            Color.clear
            if box > 0 {
                title.lineLimit(1).truncationMode(.tail)
                    .frame(width: box, height: geo.tileH, alignment: .leading)
                    .stickyNear(geo.edge, x: x, width: width) { content, proxy in
                        // The name floats from the visible left edge, as long as the tile has room for it.
                        let want = edge + 4 - proxy.frame(in: .scrollView).minX
                        return content.offset(x: min(max(0, want), max(0, width - 4 - box - 4)))
                    }
                    .alignmentGuide(.leading) { _ in -4 }
            }
        }
        .frame(width: width, height: geo.tileH, alignment: .topLeading)
        .onGeometryChange(for: CGFloat.self) { proxy in
            // Between what shows at rest and the whole tile; outside it the width stays, and so does the view.
            min(max(rest, proxy.frame(in: .scrollView).minX + width - edge), max(rest, width)).rounded(.down)
        } action: { visible = $0 }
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

/// A programme's tile as a button. On the Mac only while the pointer is, or just was, over it: hundreds of tiles stand on screen there,
/// and a button each (its press, its light under the pointer) took half the frames of every scroll. The others are drawn, and buttons
/// for VoiceOver all the same.
private struct GuideTileTap: ViewModifier {
    let button: Bool
    let action: () -> Void
    @ViewBuilder func body(content: Content) -> some View {
        #if targetEnvironment(macCatalyst)
        if button { content.modifier(LiveTapButton(dim: false, action: action)) } else {
            content.accessibilityElement(children: .ignore).accessibilityAddTraits(.isButton).accessibilityAction(.default, action)
        }
        #else
        content.modifier(LiveTapButton(dim: false, action: action))
        #endif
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

/// The stretch of the day the visible left edge is in, and how much the screen shows. Observed by the title effects and the tiles' own
/// view (`GuideStretches`), so crossing into the next stretch re-evaluates those, not the grid.
@Observable final class GuideEdge: Equatable {
    struct Place: Equatable { var bucket: Int; var width: CGFloat }
    private(set) var bucket = 0
    /// In whole stretches. Wider than any screen until the scroll view has said its own, so nothing is missing before.
    private(set) var width: CGFloat = 3000
    func take(_ place: Place) {
        if place.bucket != bucket { bucket = place.bucket }
        if place.width > 0, place.width != width { width = place.width }
    }
    static func == (a: GuideEdge, b: GuideEdge) -> Bool { a === b }
}

/// Parts of the day at their own places: only those near the screen exist (`liveGuideDrawn`), and `item` puts each at its time from the
/// left edge of the content. No stack: a stack's place depends on the widths before it, and a lazy one guesses those (F-370).
private struct GuideStretches<Item: View>: View {
    let edge: GuideEdge
    let stretches: [(from: Double, to: Double)]
    @ViewBuilder let item: (Int) -> Item

    var body: some View {
        ZStack(alignment: .topLeading) {
            ForEach(liveGuideDrawn(stretches, bucket: edge.bucket, span: Double(LiveGuideGeometry.edgeSpan), width: Double(edge.width)), id: \.self) { item($0) }
        }
    }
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
