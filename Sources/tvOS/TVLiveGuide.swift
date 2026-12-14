import SwiftUI
import SwiftlyCore
import SwiftlyDesign

/// Measures of the Apple TV guide: one set, read from `design/tokens.json` (generated `SwiftlyDesignTokens.Tv`).
/// Only the paging counts and the shift step are not tokens.
enum TVLiveSpec {
    private typealias Tokens = SwiftlyDesignTokens.Tv
    static let cellHeight = CGFloat(Tokens.sizeGuideRow)
    static let cellGap = CGFloat(Tokens.spaceGuideCellGap)
    static let pointsPerMinute = CGFloat(Tokens.sizeGuidePointsPerMinute)
    static let channelColumn = CGFloat(Tokens.sizeGuideChannelColumn)
    static let rulerHeight = CGFloat(Tokens.sizeGuideRuler)
    static let headerHeight = CGFloat(Tokens.sizeGuideHeaderHeight)
    static let nowLine = CGFloat(Tokens.sizeNowLine)
    static let tileWidth = CGFloat(Tokens.sizeGuideTileWidth)
    static let tileHeight = CGFloat(Tokens.sizeGuideTileHeight)
    static let shiftMinutes: Int = 30
    static let rowsAbove = 2
}

/// **The "Live TV" page: header with the focused programme, chips, ruler and grid.**
///
/// The grid is ONE focusable surface. Where focus goes next (LT-06: down lands on the cell under the left edge)
/// is decided by the core (`LiveGuideVm.neighbour`), so a press never reaches the system's geometric search inside
/// the grid. Chips above stay focusable only while the grid is on its top row, so an up press from a lower row cannot
/// leave the grid by itself.
struct TVLiveGuideView: View {
    let live: TVLiveModel
    var onTune: () -> Void
    /// True while the live player covers the guide; when it ends, focus returns to the grid.
    var playing = false

    @State private var focus: LiveFocus?
    /// First visible minute of the window, in minutes from the window origin.
    @State private var scrollMin: Int = 0
    @State private var detailPage: LiveCellDetail?
    @State private var menuFor: LiveFocus?
    @State private var searching = false
    @State private var dayOpen = false
    /// While the day box is open Menu belongs to it, not to the root's "back to Start" (`MainView.backStart`).
    @Environment(\.panelOpen) private var panelOpen
    @FocusState private var dayFocus: Int64?
    @State private var term = ""
    @FocusState private var searchFocus: SearchTarget?
    @FocusState private var gridFocused: Bool
    @FocusState private var firstChipFocused: Bool
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    private var viewportMinutes: Int { Int((1920 - 2 * Theme.edgePage - TVLiveSpec.channelColumn) / TVLiveSpec.pointsPerMinute) }

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            if searching {
                chips
                TVLiveSearchPage(live: live, term: $term, focus: $searchFocus) { id in
                    live.select(id); closeSearch(); onTune()
                } later: { hit in
                    closeSearch(); showLater(hit)
                } close: { closeSearch() }
            } else {
                header
                chips.zIndex(1)
                content
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
        .padding(.horizontal, Theme.edgePage)
        .padding(.top, Theme.edgeTop + Theme.stripHeight)
        .padding(.bottom, Theme.edgeTop)
        .onAppear { live.startObserving(); live.open() }
        .onDisappear { live.close(); live.stopObserving(); panelOpen.wrappedValue = false }
        .onChange(of: live.window?.version) { _, _ in seedFocus() }
        .onChange(of: term) { _, text in live.search(text) }
        // Whatever covered the grid (detail sheet, day menu) hands focus back to it.
        .onChange(of: detailPage == nil) { _, closed in if closed { gridFocused = true } }
        .onChange(of: playing) { _, on in if !on { gridFocused = true } }
        .onChange(of: dayOpen) { _, open in panelOpen.wrappedValue = open; if !open { gridFocused = true } }
        .sheet(item: Binding(get: { detailPage.map(DetailBox.init) }, set: { if $0 == nil { detailPage = nil } })) { box in  // lint-components: allow tv full-screen flow host, no package tv sheet host yet
            TVLiveDetailPage(detail: box.detail) {
                if let focus, case .tune(let id) = live.activate(row: focus.row, cell: focus.cell) { live.select(id); onTune() }
                detailPage = nil
            }
        }
    }

    private func closeSearch() { searching = false; term = ""; live.search("") }

    /// A later programme from a search hit opens its page (the core finds the cell by time).
    private func showLater(_ hit: LiveProgramHit) {
        guard let row = live.rowIndex(of: hit.channelId), let cell = live.cellAt(row: row, at: hit.start),
              let detail = live.detail(row: row, cell: cell) else { return }
        focus = LiveFocus(row: row, cell: cell)
        detailPage = detail
    }

    // MARK: Header (the focused programme: title and time at once)

    private var header: some View {
        Group {
            if let focus, let detail = live.detail(row: focus.row, cell: focus.cell) {
                // The box has a fixed height and the full block (channel, two-line title, episode, time, two-line
                // description) is taller than it. A Text squeezed by a fixed frame still draws past it, upward into the
                // tab bar, so the header picks the richest set of lines that fits instead: the description gives way
                // first, then the episode, then the title's second line. The detail page keeps every line.
                ViewThatFits(in: .vertical) {
                    programme(detail, row: focus.row, titleLines: 2, episode: true, overviewLines: 2)
                    programme(detail, row: focus.row, titleLines: 2, episode: true, overviewLines: 1)
                    programme(detail, row: focus.row, titleLines: 2, episode: true, overviewLines: 0)
                    programme(detail, row: focus.row, titleLines: 2, episode: false, overviewLines: 1)
                    programme(detail, row: focus.row, titleLines: 2, episode: false, overviewLines: 0)
                    programme(detail, row: focus.row, titleLines: 1, episode: false, overviewLines: 0)
                }
            } else {
                Text("Live TV").font(Theme.titleLarge).foregroundStyle(Theme.font)
            }
        }
        .frame(height: TVLiveSpec.headerHeight - Theme.stripHeight - 40 + SwiftlyTokens.TV.Spacing.xl, alignment: .bottomLeading)
        .accessibilityElement(children: .combine)
    }

    /// One candidate of the header: every Text at its ideal height, so `ViewThatFits` measures what it would really draw.
    private func programme(_ detail: LiveCellDetail, row: UInt32, titleLines: Int, episode: Bool, overviewLines: Int) -> some View {
        VStack(alignment: .leading, spacing: SwiftlyTokens.TV.Spacing.xs) {
            // The design's channel line above the title: "1 · Das Erste" (number, name of the focused row).
            if Int(row) < live.channelRows.count {
                let channel = live.channelRows[Int(row)].channel
                Text("\(channel.number) · \(channel.name)").font(Theme.small).foregroundStyle(Theme.fontQuiet).lineLimit(1)
            }
            Text(detail.title).font(Theme.titleLarge).foregroundStyle(Theme.font).lineLimit(titleLines)
                .fixedSize(horizontal: false, vertical: true)
            if episode, let line = detail.episodeTitle { Text(line).font(Theme.body).foregroundStyle(Theme.fontQuiet).lineLimit(1) }
            // The core's time text of an airing programme is its remaining time ("Noch 30 Min."): accent colour (design);
            // a later programme keeps the quiet time range.
            (Text(detail.timeText).foregroundStyle(detail.airing ? Theme.accent : Theme.fontVeryQuiet).fontWeight(detail.airing ? .semibold : .regular)
                + Text(detail.genre.map { " · " + $0 } ?? "").foregroundStyle(Theme.fontVeryQuiet))
                .font(Theme.small).lineLimit(1)
            // The description follows once the server sent it (the core fetches it after 500 ms of rest).
            if overviewLines > 0, let overview = detail.overview {
                Text(overview).font(Theme.small).foregroundStyle(Theme.fontQuiet).lineLimit(overviewLines)
                    .fixedSize(horizontal: false, vertical: true)
            }
        }
    }

    // MARK: Chips: Suchen, groups, day

    private var chips: some View {
        let atTop = (focus?.row ?? 0) == 0
        return HStack(spacing: SwiftlyTokens.TV.Spacing.md) {
          ScrollView(.horizontal, showsIndicators: false) {
            HStack(spacing: SwiftlyTokens.TV.Spacing.sm) {
                Button { searching = true; searchFocus = .key("a") } label: { Text("Suchen") }
                    .buttonStyle(.tvChip(selected: searching))
                    .focused($firstChipFocused)
                ForEach(live.groups, id: \.id) { group in
                    Button { live.group(group.id) } label: { Text(group.title) }
                        .buttonStyle(.tvChip(selected: live.activeGroup == group.id))
                }
                if !nowLineVisible {
                    Button { live.jumpToNow(); scrollMin = max(0, nowLine - 10) } label: { Text("‹ Jetzt") }
                        .buttonStyle(.tvChip(selected: false))
                }
            }
            .padding(.vertical, SwiftlyTokens.TV.Spacing.xs)
          }
          dayMenu
        }
        .focusSection()
        .disabled(!atTop)
        .frame(height: Theme.chipHeight + 24)
    }

    /// The design's single day dropdown at the right end of the chip row: the chip, and under it a box of the days
    /// (core titles: "Heute", "Morgen", "Mi 2.12."), the day on screen ticked, Menu closes it.
    private var dayMenu: some View {
        let current = live.days.last { $0.dayStartUtcMs <= (live.window?.window.origin ?? 0) } ?? live.days.first
        return Button { dayOpen.toggle() } label: {
            HStack(spacing: SwiftlyTokens.TV.Spacing.xs) {
                Image(systemName: "calendar")
                Text(current?.title ?? String(localized: "Heute"))
                Image(systemName: "chevron.down").font(.caption)
            }
        }
        .buttonStyle(.tvChip(selected: dayOpen))
        #if DEBUG
        // Proof hook: `-SwiftlyLiveDayPicker` opens the day box on appearance.
        .onAppear { if ProcessInfo.processInfo.arguments.contains("-SwiftlyLiveDayPicker") { dayOpen = true } }
        #endif
        .overlay(alignment: .topTrailing) {
            if dayOpen {
                VStack(spacing: SwiftlyTokens.TV.Spacing.xs) {
                    Text(live.daySheetTitle).font(Theme.small).foregroundStyle(Theme.fontQuiet)
                        .frame(maxWidth: .infinity, alignment: .leading).padding(.horizontal, SwiftlyTokens.TV.Spacing.md).padding(.vertical, SwiftlyTokens.TV.Spacing.xs)
                    // Many days (a server with a week of guide) scroll under the title and above the footnote, so the box
                    // always ends above the screen's bottom edge; focus scrolls the list.
                    ScrollView(.vertical, showsIndicators: false) {
                        VStack(spacing: SwiftlyTokens.TV.Spacing.xs) {
                        ForEach(live.days, id: \.dayStartUtcMs) { day in
                            Button { live.day(day); dayOpen = false } label: {
                                HStack {
                                    Text(day.title)
                                    Spacer(minLength: 24)
                                    if day.dayStartUtcMs == current?.dayStartUtcMs { Image(systemName: "checkmark") }
                                }
                            }
                            .buttonStyle(.tvRow(quiet: day.dayStartUtcMs != current?.dayStartUtcMs))
                            .focused($dayFocus, equals: day.dayStartUtcMs)
                        }
                        }
                    }
                    .frame(height: min(430, CGFloat(live.days.count) * 76))
                    Text(live.daySheetFootnote).font(Theme.small).foregroundStyle(Theme.fontVeryQuiet).fixedSize(horizontal: false, vertical: true)
                        .frame(maxWidth: .infinity, alignment: .leading).padding(.horizontal, SwiftlyTokens.TV.Spacing.md).padding(.vertical, SwiftlyTokens.TV.Spacing.xs)
                }
                .padding(SwiftlyTokens.TV.Spacing.xs)
                .frame(width: 420)
                .background(Theme.area, in: RoundedRectangle(cornerRadius: Theme.cornerArea, style: .continuous))
                .shadow(color: .black.opacity(0.5), radius: 30, y: 12)
                .offset(y: Theme.chipHeight + 12)
                .onAppear { dayFocus = current?.dayStartUtcMs }
                .onExitCommand { dayOpen = false }
                .focusSection()
            }
        }
    }

    private var nowLine: Int { live.window.map { Int(($0.window.now - $0.window.origin) / 60_000) } ?? 0 }
    private var nowLineVisible: Bool { nowLine >= scrollMin && nowLine <= scrollMin + viewportMinutes }

    // MARK: Body by guide state

    @ViewBuilder
    private var content: some View {
        switch live.guideState {
        case .idle, .loading:
            SwiftlySkeletonRows(.plain, count: 4, rowHeight: TVLiveSpec.cellHeight, gap: TVLiveSpec.cellGap, corner: TVSpec.corner,
                                fill: Theme.area, focusable: true, label: Text("Wird aktualisiert"))
        case .empty:
            TVLiveNotice(title: String(localized: "Keine Programmdaten"), detail: nil, action: nil)
        case .noLiveTv:
            TVLiveNotice(title: String(localized: "Auf diesem Server gibts kein Live TV."), detail: nil, action: nil)
        default:
            switch live.body {
            case .emptyGroup(_, let text):
                TVLiveNotice(title: text, detail: nil, action: (String(localized: "Alle Sender zeigen"), { live.group("all") }))
            case .grid:
                VStack(alignment: .leading, spacing: 0) {
                    banner
                    grid
                }
            }
        }
    }

    @ViewBuilder
    private var banner: some View {
        switch live.guideState {
        case .cached(let refreshing, _) where refreshing:
            Text("Wird aktualisiert").font(Theme.small).foregroundStyle(Theme.fontQuiet)
        case .stale:
            Button { live.refreshGuide() } label: { Text("Aktualisieren") }.buttonStyle(.tvChip(selected: false))
        case .offline:
            Text("Kein Netz").font(Theme.small).foregroundStyle(Theme.fontQuiet)
        default: EmptyView()
        }
    }

    // MARK: Grid

    /// The grid fills exactly the room below header and chips (one fixed-size, clipped focus surface), so the system never
    /// has a reason to scroll the page: header, chips, ruler and channel column stay, only the rows inside move.
    private var grid: some View {
        GeometryReader { geo in
            let fit = max(1, Int((geo.size.height - TVLiveSpec.rulerHeight) / (TVLiveSpec.cellHeight + TVLiveSpec.cellGap)))
            let focusRow = Int(focus?.row ?? 0)
            let first = max(0, min(focusRow - TVLiveSpec.rowsAbove, max(0, live.guideRows.count - fit)))
            let last = min(live.guideRows.count, first + fit)
            VStack(alignment: .leading, spacing: 0) {
                ruler.overlay(alignment: .topLeading) { nowTag }
                ZStack(alignment: .topLeading) {
                    ForEach(first..<max(first, last), id: \.self) { index in
                        row(index)
                            .offset(y: CGFloat(index - first) * (TVLiveSpec.cellHeight + TVLiveSpec.cellGap))
                    }
                    nowLineView(rowsShown: last - first)
                }
                .frame(width: geo.size.width, alignment: .topLeading)
                .clipped()
            }
            .frame(width: geo.size.width, height: geo.size.height, alignment: .topLeading)
            .clipped()
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .focusable()
        .focused($gridFocused)
        .focusEffectDisabled()
        .onMoveCommand(perform: move)
        .onTapGesture { activate() }
        .onPlayPauseCommand { activate() }
        .onLongPressGesture(minimumDuration: 0.5) { if let focus { menuFor = focus } }
        .swiftlyActionList(
            Text(verbatim: String(localized: "Sender")), isPresented: Binding(get: { menuFor != nil }, set: { if !$0 { menuFor = nil } }),
            showsTitle: false
        ) { menu }
        .onAppear { seedFocus(); gridFocused = true }
        .accessibilityElement(children: .contain)
    }

    /// Generous measures (pt) of the now tag's half width and a tick label, for the overlap test.
    private static let nowTagHalfWidth: CGFloat = 70
    private static let tickLabelWidth: CGFloat = 80

    private var ruler: some View {
        ZStack(alignment: .topLeading) {
            ForEach(live.ruler, id: \.minute) { tick in
                let x = (CGFloat(tick.minute) - CGFloat(scrollMin)) * TVLiveSpec.pointsPerMinute
                // The now tag (centred on the line) wins over a tick label it would cover.
                let nowX = (CGFloat(nowLine) - CGFloat(scrollMin)) * TVLiveSpec.pointsPerMinute
                let covered = nowLineVisible && !live.nowLabel.isEmpty
                    && x < nowX + Self.nowTagHalfWidth && x + Self.tickLabelWidth > nowX - Self.nowTagHalfWidth
                if x >= 0 && !covered {
                    Text(tick.label)
                        .font(Theme.small).foregroundStyle(Theme.fontQuiet)
                        .offset(x: TVLiveSpec.channelColumn + x)
                }
            }
        }
        // Full width: the ticks are offset children, so without it the clip box is as wide as one label and hides them all.
        .frame(maxWidth: .infinity, minHeight: TVLiveSpec.rulerHeight, maxHeight: TVLiveSpec.rulerHeight, alignment: .topLeading)
        .clipped()
    }

    private func row(_ index: Int) -> some View {
        let channel = index < live.channelRows.count ? live.channelRows[index].channel : nil
        return HStack(spacing: 0) {
            // The design's channel column: number column, then the name in a pill.
            HStack(spacing: SwiftlyTokens.TV.Spacing.xs) {
                Text(channel?.number ?? "").font(Theme.small.weight(.semibold)).foregroundStyle(Theme.fontVeryQuiet)
                    .lineLimit(1).minimumScaleFactor(0.7).frame(width: 72, alignment: .leading)
                Text(channel?.name ?? "").font(Theme.small.weight(.semibold)).foregroundStyle(Theme.fontQuiet)
                    .lineLimit(2).multilineTextAlignment(.center).minimumScaleFactor(0.8)
                    .padding(.horizontal, SwiftlyTokens.TV.Spacing.xs)
                    .frame(width: 144, height: 92)
                    .background(Theme.area, in: RoundedRectangle(cornerRadius: TVSpec.corner))
            }
            .frame(width: TVLiveSpec.channelColumn, alignment: .leading)
            ZStack(alignment: .topLeading) {
                ForEach(Array(live.guideRows[index].cells.enumerated()), id: \.offset) { cellIndex, cell in
                    cellView(cell, focused: focus?.row == UInt32(index) && focus?.cell == UInt32(cellIndex))
                }
            }
            .frame(maxWidth: .infinity, alignment: .topLeading)
            .clipped()
        }
        .frame(height: TVLiveSpec.cellHeight)
    }

    private func cellView(_ cell: LiveGuideCell, focused: Bool) -> some View {
        let rawX = (CGFloat(cell.startMin) - CGFloat(scrollMin)) * TVLiveSpec.pointsPerMinute
        let rawWidth = CGFloat(cell.endMin - cell.startMin) * TVLiveSpec.pointsPerMinute - TVLiveSpec.cellGap
        // A programme that began before the left edge keeps only its visible part (title stays on screen); a very short
        // one keeps a minimum width so the focus block never vanishes, and hides its text when it cannot fit.
        let x = max(rawX, 0)
        // A programme that already ended left of the edge draws nothing (no ghost cell under the current one).
        let gone = rawX + rawWidth <= 0
        let width = gone ? 0 : max(SwiftlyTokens.TV.Size.guideCellMinTv, rawWidth - (x - rawX))
        let showsText = !gone && width >= 2 * SwiftlyTokens.TV.Spacing.sm + SwiftlyTokens.TV.Size.guideCellMinTv
        var isGap = false
        if case .gap = cell.kind { isGap = true }
        return Text(showsText ? (isGap ? String(localized: "Keine Programmdaten") : cell.title) : "")
            .font(Theme.tile)
            .foregroundStyle(focused ? Theme.reason : (isGap ? Theme.fontVeryQuiet : Theme.font))
            .lineLimit(2)
            .padding(.horizontal, SwiftlyTokens.TV.Spacing.sm)
            .frame(width: width, height: TVLiveSpec.cellHeight, alignment: .leading)
            .background(focused ? Theme.font : Theme.area, in: RoundedRectangle(cornerRadius: TVSpec.corner))
            .scaleEffect(focused && !reduceMotion ? Theme.focusMagnifierWide : 1)
            .animation(SwiftlyMotion.resolve(Theme.focusAnimation, reduceMotion: reduceMotion), value: focused)
            .offset(x: x)
            .opacity(gone ? 0 : 1)
            .accessibilityHidden(gone)
            .accessibilityLabel(cell.label)
    }

    private func nowLineView(rowsShown: Int) -> some View {
        let x = (CGFloat(nowLine) - CGFloat(scrollMin)) * TVLiveSpec.pointsPerMinute + TVLiveSpec.channelColumn
        return Rectangle().fill(Theme.font.opacity(0.28)).frame(width: TVLiveSpec.nowLine)
            .frame(height: CGFloat(rowsShown) * (TVLiveSpec.cellHeight + TVLiveSpec.cellGap))
            .offset(x: x).opacity(nowLineVisible ? 1 : 0).allowsHitTesting(false)
    }

    /// The now tag above the line (design `.nowtag`: accent pill, centred on the line, text from the core).
    private var nowTag: some View {
        let x = (CGFloat(nowLine) - CGFloat(scrollMin)) * TVLiveSpec.pointsPerMinute + TVLiveSpec.channelColumn
        return Text(verbatim: live.nowLabel)
            .font(Theme.group).monospacedDigit().foregroundStyle(Theme.onAccent)
            .padding(.horizontal, SwiftlyTokens.TV.Spacing.xs).frame(height: 36)
            .background(Theme.accent, in: Capsule())
            .fixedSize()
            .position(x: x, y: 22)
            .frame(maxWidth: .infinity, minHeight: TVLiveSpec.rulerHeight, maxHeight: TVLiveSpec.rulerHeight, alignment: .topLeading)
            .opacity(nowLineVisible && !live.nowLabel.isEmpty ? 1 : 0).allowsHitTesting(false)
    }

    // MARK: Remote

    private func seedFocus() {
        guard focus == nil || live.guideRows.isEmpty == false && focus.map({ Int($0.row) >= live.guideRows.count }) == true else { return }
        guard !live.guideRows.isEmpty else { return }
        let start = live.initialFocus()
        focus = start
        revealFocus()
    }

    private func move(_ direction: MoveCommandDirection) {
        guard let current = focus else { return }
        let dir: LiveDir
        switch direction {
        case .up: dir = .up
        case .down: dir = .down
        case .left: dir = .left
        case .right: dir = .right
        @unknown default: return
        }
        switch live.neighbour(row: current.row, cell: current.cell, dir: dir) {
        case .cell(let next):
            focus = next
            if dir == .up || dir == .down { live.focused(row: next.row) }
            revealFocus()
        case .paged(let row, let at):
            if let cell = live.cellAt(row: row, at: at) { focus = LiveFocus(row: row, cell: cell); revealFocus() }
        case .edge:
            // Top edge of the grid: up goes to the chips (the system would skip them for the tab bar).
            if dir == .up { firstChipFocused = true }
        }
    }

    /// Keeps the focused cell inside the visible minutes: left/right shift in 30-minute steps.
    private func revealFocus() {
        guard let focus, focus.row < live.guideRows.count, Int(focus.cell) < live.guideRows[Int(focus.row)].cells.count else { return }
        let cell = live.guideRows[Int(focus.row)].cells[Int(focus.cell)]
        var target = scrollMin
        while Int(cell.startMin) < target { target -= TVLiveSpec.shiftMinutes }
        while Int(cell.startMin) >= target + viewportMinutes { target += TVLiveSpec.shiftMinutes }
        target = max(0, target)
        if target != scrollMin { withAnimation(reduceMotion ? Theme.fadeReduced : Theme.focusAnimation) { scrollMin = target } }
    }

    private func activate() {
        guard let focus else { return }
        switch live.activate(row: focus.row, cell: focus.cell) {
        case .tune(let id): live.select(id); onTune()
        case .detail(let detail): detailPage = detail
        case .nothing: break
        }
    }

    @ViewBuilder
    private var menu: some View {
        if let menuFor, menuFor.row < live.channelRows.count {
            let channel = live.channelRows[Int(menuFor.row)].channel
            Button(String(localized: "Einschalten")) { live.select(channel.id); onTune() }
            Button(channel.favourite ? String(localized: "Aus Favoriten") : String(localized: "Zu Favoriten")) { live.toggleFavourite(channel.id) }
            Button(String(localized: "Infos zur Sendung")) {
                if let detail = live.detail(row: menuFor.row, cell: menuFor.cell) { detailPage = detail }
            }
            Button(String(localized: "Programm von \(channel.name)")) { focus = LiveFocus(row: menuFor.row, cell: live.cellAt(row: menuFor.row, at: Int64(live.window?.window.now ?? 0)) ?? 0); revealFocus() }
            Button(String(localized: "Sender ausblenden"), role: .destructive) { live.hide(channel.id) }
        }
    }
}

private struct DetailBox: Identifiable {
    let detail: LiveCellDetail
    var id: String { detail.channelId + detail.title + detail.timeText }
}

/// A later programme: title, time, genre, "Einschalten" (a page, not a sheet, on TV; here a full sheet).
struct TVLiveDetailPage: View {
    let detail: LiveCellDetail
    var tune: () -> Void
    var body: some View {
        VStack(alignment: .leading, spacing: SwiftlyTokens.TV.Spacing.sm) {
            Text(detail.title).font(Theme.titleLarge).foregroundStyle(Theme.font).lineLimit(2)
            if let episode = detail.episodeTitle { Text(episode).font(Theme.body).foregroundStyle(Theme.fontQuiet).lineLimit(2) }
            Text([detail.timeText, detail.metaText].filter { !$0.isEmpty }.joined(separator: " · ")).font(Theme.small).foregroundStyle(Theme.fontVeryQuiet)
            if let overview = detail.overview { Text(overview).font(Theme.body).foregroundStyle(Theme.fontQuiet).lineLimit(6).frame(maxWidth: TVSpec.messageWidth, alignment: .leading) }
            Button(action: tune) { Text(detail.tuneLabel) }.buttonStyle(.tv())
        }
        .padding(Theme.edgePage)
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .leading)
    }
}

/// A full-page state with one action (no Live TV, empty group, server not answering): the shared status page.
struct TVLiveNotice: View {
    let title: String
    let detail: String?
    let action: (String, () -> Void)?
    var body: some View {
        SwiftlyStatusPage(.empty, symbol: Image(icon: "tv", size: nil), title: Text(verbatim: title),
                          text: detail.map { Text(verbatim: $0) },
                          primary: action.map { SwiftlyStatusAction(Text(verbatim: $0.0), perform: $0.1) }, look: .app)
            .frame(maxWidth: .infinity, maxHeight: .infinity)
    }
}


/// **Search in the guide: the TV keyboard on the left, channels and programmes as rows on the right.**
/// The core filters (`search_hits`); an empty hit list shows "Nichts gefunden für …" with "Suche löschen".
struct TVLiveSearchPage: View {
    let live: TVLiveModel
    @Binding var term: String
    var focus: FocusState<SearchTarget?>.Binding
    var tune: (String) -> Void
    var later: (LiveProgramHit) -> Void
    var close: () -> Void

    var body: some View {
        content
            .searchable(text: $term, prompt: Text("Sender oder Sendung"))  // lint-components: allow tv system search (always listen to Apple)
            // Menu on the system search field too (it lies outside `content`): the search closes, back to the guide.
            .onExitCommand { close() }
    }

    private var content: some View {
        HStack(alignment: .top, spacing: SwiftlyTokens.TV.Spacing.xl + SwiftlyTokens.TV.Spacing.xs) {
            ScrollView {
                LazyVStack(alignment: .leading, spacing: SwiftlyTokens.TV.Spacing.xs) {
                    if term.isEmpty {
                        EmptyView()
                    } else if live.hits.channels.isEmpty && live.hits.airing.isEmpty && live.hits.later.isEmpty {
                        SwiftlyStatusPage(symbol: "magnifyingglass", title: "Nichts gefunden für „\(term)“.",
                                          primary: ("Suche löschen", { close() }))
                            .fixedSize(horizontal: false, vertical: true)
                    } else {
                        ForEach(live.hits.channels, id: \.self) { index in
                            if Int(index) < live.channelRows.count {
                                let row = live.channelRows[Int(index)]
                                resultRow(nil, "\(row.channel.number)  \(row.channel.name)", row.now?.title, accent: false) { tune(row.channel.id) }
                            }
                        }
                        ForEach(live.hits.airing, id: \.self) { hit in
                            resultRow(hit.startText, hit.title, hit.metaText, accent: true) { tune(hit.channelId) }
                        }
                        ForEach(live.hits.later, id: \.self) { hit in
                            resultRow(hit.startText, hit.title, hit.dayMetaText, accent: false) { later(hit) }
                        }
                    }
                }
            }
        }
        .padding(.top, SwiftlyTokens.TV.Spacing.sm)
        .onExitCommand { close() }
    }

    /// Design `.srow`: start time column (150 pt), title, trailing meta line (accent while airing).
    private func resultRow(_ time: String?, _ title: String, _ meta: String?, accent: Bool, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            HStack(spacing: SwiftlyTokens.TV.Spacing.md) {
                Text(time ?? "").font(Theme.small).monospacedDigit().opacity(0.6).frame(width: 150, alignment: .leading)
                Text(title).font(Theme.tile).lineLimit(1).frame(maxWidth: .infinity, alignment: .leading)
                if let meta {
                    Text(meta).font(Theme.small).foregroundStyle(accent ? Theme.accent : Theme.fontVeryQuiet).lineLimit(1)
                }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
        }
        .buttonStyle(.tvRow())
    }
}

/// **"Sender bearbeiten": one row per channel with Favorit and Sichtbar** (hidden only on this device).
struct TVLiveEditPage: View {
    let live: TVLiveModel
    var done: () -> Void

    var body: some View {
        let channels = live.allForEdit().sorted { $0.number.localizedStandardCompare($1.number) == .orderedAscending }
        let hidden = Set(live.hidden.map(\.id))
        VStack(alignment: .leading, spacing: SwiftlyTokens.TV.Spacing.sm) {
            Text("Sender bearbeiten").font(Theme.titleLarge).foregroundStyle(Theme.font)
            Text(live.favouritesOnServer ? "Ausgeblendete Sender fehlen überall, auch beim Umschalten. Gilt nur auf diesem Apple TV."
                 : "Favoriten gelten nur auf diesem Apple TV. Ausgeblendete Sender fehlen überall, auch beim Umschalten.")
                .font(Theme.small).foregroundStyle(Theme.fontQuiet)
            ScrollView {
                LazyVStack(alignment: .leading, spacing: SwiftlyTokens.TV.Spacing.xs) {
                    ForEach(channels, id: \.id) { channel in
                        HStack(spacing: SwiftlyTokens.TV.Spacing.sm) {
                            Text("\(channel.number)  \(channel.name)").font(Theme.tile).foregroundStyle(Theme.font).lineLimit(1)
                            Spacer()
                            Button { live.setFavourite(channel.id) } label: { Text("Favorit") }
                                .accessibilityLabel(Text("Favorit, \(channel.name)"))
                                .buttonStyle(.tvChip(selected: channel.favourite))
                            Button { live.setHidden(channel.id, !hidden.contains(channel.id)) } label: { Text("Sichtbar") }
                                .accessibilityLabel(Text("Sichtbar, \(channel.name)"))
                                .buttonStyle(.tvChip(selected: !hidden.contains(channel.id)))
                        }
                    }
                }
                .padding(.vertical, SwiftlyTokens.TV.Spacing.xs)
            }
        }
        .padding(Theme.edgePage)
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
        .background(Theme.reason.ignoresSafeArea())
        .onExitCommand(perform: done)
    }
}

