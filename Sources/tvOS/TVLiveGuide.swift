import SwiftUI
import SwiftlyCore
import SwiftlyDesign

/// Measures of the Apple TV guide: one set, read from `design/tokens/tokens.json` (generated `SwiftlyDesignTokens.Tv`).
/// Only the paging counts and the shift step are not tokens.
enum TVLiveSpec {
    private typealias Tokens = SwiftlyDesignTokens.Tv
    static let cellHeight = CGFloat(Tokens.sizeGuideRow)
    static let cellGap = CGFloat(Tokens.spaceGuideCellGap)
    static let pointsPerMinute = CGFloat(Tokens.sizeGuidePointsPerMinute)
    static let channelColumn = CGFloat(Tokens.sizeGuideChannelColumn)
    static let rulerHeight = CGFloat(Tokens.sizeGuideRuler)
    static let nowLine = CGFloat(Tokens.sizeNowLine)
    static let tileWidth = CGFloat(Tokens.sizeGuideTileWidth)
    static let tileHeight = CGFloat(Tokens.sizeGuideTileHeight)
    /// The logo in the channel column: half a row high, 4:3, so number and name keep the rest of the column.
    static let logoHeight = (cellHeight / 2).rounded()
    static let logoWidth = (logoHeight * 4 / 3).rounded()
    static let shiftMinutes: Int = 30
    static let rowsAbove = 2
}

/// Back on the Live TV page: the app's root handler (`MainView.backStart`) asks this at the moment of the press, because it
/// catches Back before the page does.
@MainActor
enum LiveBack {
    static var pageHasFocus = false
    /// Closes what the page has open; `false` when nothing was open (the root then lifts the focus to the tab).
    static var press: (() -> Bool)?
}

/// **The "Live TV" page: chips, ruler and grid, as the Mac's guide.**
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
    /// False while another section is in front of this one.
    @Environment(\.sectionActive) private var inFront

    @State private var focus: LiveFocus?
    /// First visible minute of the window, in minutes from the window origin.
    @State private var scrollMin: Int = 0
    /// The first row at the top of the grid, as drawn: follows the wanted top row with the focus animation, so up and down
    /// glide like a system list instead of jumping a row at a time.
    @State private var rowTop: CGFloat = 0
    @State private var detailPage: LiveCellDetail?
    /// The held cell, by its channel: the rows may change under the open menu.
    @State private var menuFor: HeldCell?
    @State private var searching = false
    @State private var dayOpen = false
    @FocusState private var dayFocus: Int64?
    @State private var term = ""
    @FocusState private var searchFocus: SearchTarget?
    @FocusState private var gridFocused: Bool
    @FocusState private var firstChipFocused: Bool
    /// The catch between chips and grid (see `upCatch`).
    @FocusState private var catchFocused: Bool
    /// A chip of the row holds focus (Back belongs to the page then too).
    @FocusState private var chipFocus: String?
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    private var viewportMinutes: Int { Int((1920 - Theme.edgePage - TVLiveSpec.channelColumn) / TVLiveSpec.pointsPerMinute) }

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
                // The Mac's page: no programme header above the grid, the chips sit right under the tab bar and the grid
                // takes the rest of the screen (the focused programme's two lines are in its cell; Select opens the rest).
                chips.zIndex(1)
                upCatch
                // The grid runs to the screen's right and bottom edges (later programmes and the next channels peek in), so
                // the screen is the guide, as on the Mac.
                content
                    .padding(.trailing, -Theme.edgePage)
                    .ignoresSafeArea(edges: .bottom)
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
        .padding(.horizontal, Theme.edgePage)
        .padding(.top, Theme.edgeTop + Theme.stripHeight)
        // The page's own margin, as Filme and Suche: the system's safe area would add a second one at the sides.
        .ignoresSafeArea(edges: .horizontal)
        // The glow every page carries: Live TV has no picture of its own, so the start page's, as on Search and Merkliste.
        .lookGlow(image: StartGlow.image)
        // **Back never leaves Live TV.** It closes what is open (day box, search); in the grid it brings the view back to
        // now on the channel it starts on. The tab bar stays one press up, as on every page.
        .onExitCommand { back() }
        .onChange(of: ownsFocus, initial: true) { _, now in LiveBack.pageHasFocus = now }
        .onAppear { LiveBack.press = back }
        .onDisappear { LiveBack.pageHasFocus = false; LiveBack.press = nil }
        .onAppear { live.startObserving(); if inFront { live.open() } }
        .onDisappear { live.close(); live.stopObserving() }
        // The page stays built behind the other sections, so coming back is no new appearance: without this a list that failed
        // while the server was away was never asked for again (F-42 b).
        .onChange(of: inFront) { _, now in if now { live.open() } else { live.close() } }
        .showsChannelList("page", host: live)
        .onChange(of: live.window?.version) { _, _ in seedFocus() }
        // A group chip or a hidden channel changes the rows without a new window: the focus moves to a row that exists, and a menu
        // whose channel is gone closes.
        .onChange(of: live.guideOrder) { _, order in
            seedFocus()
            if let held = menuFor, !order.contains(held.channelId) { menuFor = nil }
        }
        .onChange(of: term) { _, text in live.search(text) }
        // Whatever covered the grid (detail sheet, day menu) hands focus back to it, unless the page's button started the player.
        .onChange(of: detailPage == nil) { _, closed in if closed, !playing { gridFocused = true } }
        .onChange(of: playing) { _, on in
            guard !on else { return }
            // Back from the player: the focus stands on the channel just watched, airing now (the core's start rule).
            if !live.guideRows.isEmpty { focus = live.initialFocus(); revealFocus() }
            gridFocused = true
        }
        // A closed day box hands the focus back by how it closed: a chosen day to the grid, Back to the day button.
        .sheet(item: Binding(get: { detailPage.map(DetailBox.init) }, set: { if $0 == nil { detailPage = nil } })) { box in  // lint-components: allow tv full-screen flow host, no package tv sheet host yet
            // The button tunes the channel of the programme on the page. Asking the grid what a press on the cell does answered
            // "show the page" for a later programme, so the button only closed the page.
            TVLiveDetailPage(detail: box.detail) {
                live.select(box.detail.channelId)
                detailPage = nil
                onTune()
            }
        }
    }

    /// The page holds the focus somewhere: grid, a chip, the day box or the search.
    private var ownsFocus: Bool { gridFocused || catchFocused || chipFocus != nil || firstChipFocused || dayFocus != nil || dayOpen || searching }

    /// Back inside the page: close the day box or the search. In grid and chips nothing is open: the root sends the focus up
    /// to the "Live TV" tab and the guide keeps its place for the way back down.
    @discardableResult private func back() -> Bool {
        if dayOpen { dayOpen = false; chipFocus = "day"; return true }
        if searching { closeSearch(); gridFocused = true; return true }
        // Nothing open: the root lifts the focus to the tab and the list stays exactly as it is (resetting it
        // flashed channel 2 and scrolled the list to the top on the way up).
        return false
    }

    private func closeSearch() { searching = false; term = ""; live.search("") }

    /// A later programme from a search hit opens its page (the core finds the cell by time).
    private func showLater(_ hit: LiveProgramHit) {
        // The search looks through every channel: one outside the chosen group has its row only in "Alle Sender".
        if live.rowIndex(of: hit.channelId) == nil { live.group("all"); live.refresh() }
        guard let row = live.rowIndex(of: hit.channelId), let cell = live.cellAt(row: row, at: hit.start),
              let detail = live.detail(row: row, cell: cell) else { return }
        focus = live.focusAt(row: row, at: hit.start)
        detailPage = detail
    }

    /// Nothing of the grid lies above the focus: its first row, or no grid at all (a notice stands in its place).
    private var atTop: Bool { (focus?.row ?? 0) == 0 || live.guideRows.isEmpty }

    /// **Up inside the grid stays in the grid.** The grid is one focus surface that moves its own focus; the system still
    /// looks for something above it on an up press and, with the chips off below row 0, took the tab bar ("Suche") while
    /// the grid moved its row too: two things lit at once. This thin, invisible target lies right above the grid while
    /// the focus is below row 0, so the system lands here instead and it hands focus straight back to the grid.
    private var upCatch: some View {
        Color.clear.frame(maxWidth: .infinity).frame(height: 1)
            .focusable(!atTop && !searching)
            .focused($catchFocused)
            .focusEffectDisabled()
            .onChange(of: catchFocused) { _, now in if now { gridFocused = true } }
            .accessibilityHidden(true)
    }

    // MARK: Chips: Suchen, groups, day

    private var chips: some View {
        HStack(spacing: SwiftlyTokens.TV.Spacing.md) {
          ScrollView(.horizontal, showsIndicators: false) {
            HStack(spacing: SwiftlyTokens.TV.Spacing.sm) {
                Button { searching = true; searchFocus = .key("a") } label: { Text("Suchen") }
                    .buttonStyle(.tvChip(selected: searching))
                    .focused($firstChipFocused)
                ForEach(live.groups, id: \.id) { group in
                    Button { live.group(group.id) } label: { Text(group.title) }
                        .buttonStyle(.tvChip(selected: live.activeGroup == group.id))
                        .focused($chipFocus, equals: group.id)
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
                Image(icon: "calendar")
                Text(current?.title ?? String(localized: "Heute"))
                Image(icon: "chevron.down").font(.caption)
            }
        }
        .buttonStyle(.tvChip(selected: dayOpen))
        .focused($chipFocus, equals: "day")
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
                            Button { live.day(day); dayOpen = false; gridFocused = true } label: {
                                HStack {
                                    Text(day.title)
                                    Spacer(minLength: 24)
                                    if day.dayStartUtcMs == current?.dayStartUtcMs { Image(icon: "checkmark") }
                                }
                            }
                            .buttonStyle(DayRowStyle(selected: day.dayStartUtcMs == current?.dayStartUtcMs))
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
                .onExitCommand { dayOpen = false; chipFocus = "day" }
                .focusSection()
            }
        }
    }

    private var nowLine: Int { live.window.map { Int(($0.window.now - $0.window.origin) / 60_000) } ?? 0 }
    private var nowLineVisible: Bool { nowLine >= scrollMin && nowLine <= scrollMin + viewportMinutes }

    // MARK: Body by guide state

    @ViewBuilder
    private var content: some View {
        switch liveGuideShows(live.guideState, hasRows: !live.guideRows.isEmpty) {
        case .loading:
            SwiftlySkeletonRows(.plain, count: 4, rowHeight: TVLiveSpec.cellHeight, gap: TVLiveSpec.cellGap, corner: TVSpec.corner,
                                fill: Theme.area, focusable: true, label: Text("Wird aktualisiert"))
        case .empty:
            TVLiveNotice(title: String(localized: "Keine Programmdaten"), detail: nil, action: nil)
        case .noLiveTv:
            TVLiveNotice(title: String(localized: "Auf diesem Server gibts kein Live TV."), detail: nil, action: nil)
        case .failed(let failure):
            TVLiveNotice(title: failure.map { live.listFailureText($0) } ?? String(localized: "Kein Netz"), detail: nil,
                         action: (String(localized: "Aktualisieren"), { live.refreshGuide() }))
        case .grid:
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
        case .stale, .neverUpdated:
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
            // Rows that touch the bottom edge count too: the next channel peeks in under the last whole row.
            let fit = max(1, Int(((geo.size.height - TVLiveSpec.rulerHeight) / (TVLiveSpec.cellHeight + TVLiveSpec.cellGap)).rounded(.up)))
            let focusRow = Int(focus?.row ?? 0)
            // At the end the last channel stands whole, above the edge (the peek row is not a place to rest).
            let first = max(0, min(focusRow - TVLiveSpec.rowsAbove, max(0, live.guideRows.count - max(1, fit - 1))))
            let last = min(live.guideRows.count, first + fit)
            let visibleChannels = live.guideRows[first..<last].map(\.channelId)
            let pitch = TVLiveSpec.cellHeight + TVLiveSpec.cellGap
            // While the rows glide, the ones coming in and going out are drawn too (two spare on each side).
            let lo = max(0, min(first, Int(rowTop.rounded(.down))) - 2)
            let hi = min(live.guideRows.count, max(last, Int(rowTop.rounded(.up)) + fit) + 2)
            // The rows go into their views as values: a row drawn once more after the list got shorter still has its own data.
            let lines = liveGuideLines(live.guideRows, in: lo..<max(lo, hi), channels: live.rowsById)
            VStack(alignment: .leading, spacing: 0) {
                ruler.overlay(alignment: .topLeading) { nowTag }
                ZStack(alignment: .topLeading) {
                    ForEach(lines) { line in
                        row(line)
                            .offset(y: (CGFloat(line.index) - rowTop) * pitch)
                    }
                    nowLineView(rowsShown: last - first)
                }
                .frame(width: geo.size.width, alignment: .topLeading)
                .clipped()
            }
            .frame(width: geo.size.width, height: geo.size.height, alignment: .topLeading)
            .clipped()
            .onAppear { rowTop = CGFloat(first) }
            .onChange(of: visibleChannels, initial: true) { _, ids in
                live.visibleChannelRows(ids)
            }
            .onChange(of: first) { _, now in
                guard liveGuideGlides(from: Double(rowTop), rows: live.guideRows.count) else { rowTop = CGFloat(now); return }
                withAnimation(reduceMotion ? Theme.fadeReduced : Theme.focusAnimation) { rowTop = CGFloat(now) }
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        // **Select is a button's press, not a tap gesture.** On a focusable view with a tap and a long-press gesture the
        // real Siri Remote's click often did nothing until it was pressed again and again (tvOS 18+ SwiftUI
        // drops clicks on gesture views, the simulator's press always arrives). A button takes the press itself; the long
        // press for the channel menu rides along and keeps the release that follows it from also tuning.
        .wrappedAsGridButton(press: {
            // The release after a hold comes while the menu is up, if it comes at all (the menu may take it): it must not tune.
            // The open menu itself is the mark; a flag of its own stayed set after Back and ate the next press.
            guard menuFor == nil else { return }
            AppLog.writeOut("[Live] OK im Raster auf \(focus.map { "\($0.row)/\($0.cell)" } ?? "-")")
            activate()
        })
        .focused($gridFocused)
        .focusEffectDisabled()
        .onMoveCommand(perform: move)
        .simultaneousGesture(LongPressGesture(minimumDuration: 0.5).onEnded { _ in
            guard let focus, let row = guideRow(focus) else { return }
            menuFor = HeldCell(channelId: row.channelId, row: Int(focus.row), start: cell(focus)?.start)
        })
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

    private func row(_ line: LiveGuideLine) -> some View {
        let channel = line.channel?.channel
        return HStack(spacing: 0) {
            // The iPad's channel column: logo, then number over name, on the page without a plate.
            HStack(spacing: SwiftlyTokens.TV.Spacing.sm) {
                if let channel { LiveLogoImage(channel: channel, serverURL: nil, width: TVLiveSpec.logoWidth, height: TVLiveSpec.logoHeight) }
                VStack(alignment: .leading, spacing: 0) {
                    Text(channel?.number ?? "").font(Theme.small).foregroundStyle(Theme.fontQuiet)
                        .monospacedDigit().lineLimit(1)
                    Text(channel?.name ?? "").font(Theme.tile).foregroundStyle(Theme.font)
                        .lineLimit(1).minimumScaleFactor(0.7).truncationMode(.tail)
                }
                Spacer(minLength: 0)
            }
            .padding(.trailing, SwiftlyTokens.TV.Spacing.sm)
            .frame(width: TVLiveSpec.channelColumn, alignment: .leading)
            ZStack(alignment: .topLeading) {
                ForEach(Array(line.row.cells.enumerated()), id: \.offset) { cellIndex, cell in
                    cellView(cell, channel: line.channel,
                             focused: (gridFocused || catchFocused) && focus?.row == UInt32(line.index) && focus?.cell == UInt32(cellIndex))
                }
            }
            .frame(maxWidth: .infinity, alignment: .topLeading)
            .clipped()
        }
        .frame(height: TVLiveSpec.cellHeight)
    }

    private func cellView(_ cell: LiveGuideCell, channel: LiveChannelRow?, focused: Bool) -> some View {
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
        return VStack(alignment: .leading, spacing: SwiftlyTokens.TV.Spacing.xs) {
            Text(showsText ? (isGap ? String(localized: "Keine Programmdaten") : cell.title) : "")
                .font(Theme.tile)
                .foregroundStyle(focused ? Theme.reason : (isGap ? Theme.fontVeryQuiet : Theme.font))
                .lineLimit(1)
            // The Mac's second line: "Noch 24 Min." for what airs, the start time for what comes later.
            if showsText, let meta = meta(cell, channel: channel) {
                // Whole or not at all: a cut time ("16:…", "Noch 5…") says nothing. The title may end in an ellipsis.
                ViewThatFits(in: .horizontal) {
                    Text(verbatim: meta).font(Theme.small).monospacedDigit().lineLimit(1).fixedSize()
                        .foregroundStyle(focused ? Theme.reason.opacity(0.7) : Theme.fontQuiet)
                    Color.clear.frame(width: 0, height: 0)
                }
            }
        }
            .padding(.horizontal, SwiftlyTokens.TV.Spacing.sm)
            .frame(width: width, height: TVLiveSpec.cellHeight, alignment: .leading)
            .background(focused ? Theme.font : Theme.area, in: RoundedRectangle(cornerRadius: TVSpec.corner))
            // A wide programme grows by what a tile grows, not by its own width: scaled from its centre, a day-long cell
            // pushed its title out past the left edge.
            .animation(SwiftlyMotion.resolve(Theme.focusAnimation, reduceMotion: reduceMotion)) {
                $0.scaleEffect(focused && !reduceMotion ? 1 + (Theme.focusMagnifierWide - 1) * min(1, TVLiveSpec.tileWidth / max(width, 1)) : 1)
            }
            // **Colour and fill jump, only the size glides** (measured on a recording): fading both through grey
            // made every step up or down look like the two cells moving "rein und raus".
            .offset(x: x)
            .opacity(gone ? 0 : 1)
            .accessibilityHidden(gone)
            .accessibilityLabel(cell.label)
    }

    /// The cell's second line, as the Mac's guide: remaining time of what airs, start time of a later programme.
    private func meta(_ cell: LiveGuideCell, channel: LiveChannelRow?) -> String? {
        switch cell.kind {
        case .gap: return nil
        case .block: return cell.startText
        case .program:
            // The time left only from a row that shows this very programme (`LiveGuideCell.remainingText(from:)`).
            return cell.remainingText(from: channel) ?? cell.startText
        }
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

    /// The first focus, and the same focus after the rows changed: the rows are there before their programmes, so an index
    /// taken then points at another programme once they arrive. The core says where the focus belongs now (`refocus`).
    private func seedFocus() {
        guard !live.guideRows.isEmpty else { return }
        let next = focus.flatMap { Int($0.row) < live.guideRows.count ? live.refocus($0) : nil } ?? live.initialFocus()
        guard next != focus else { return }
        focus = next
        revealFocus()
    }

    @State private var lastVerticalMove: TimeInterval = 0
    @State private var heldSteps = 0

    private func move(_ direction: MoveCommandDirection) {
        guard focus != nil else { return }
        let dir: LiveDir
        switch direction {
        case .up: dir = .up
        case .down: dir = .down
        case .left: dir = .left
        case .right: dir = .right
        @unknown default: return
        }
        // **Held Up or Down runs faster.** Presses that follow each other within 0.2 s are a held button: after the third one each
        // press moves three channels, so a long guide can be crossed by holding the button (one step per event took minutes).
        let now = Date.timeIntervalSinceReferenceDate
        if (dir == .up || dir == .down), now - lastVerticalMove < 0.2 { heldSteps += 1 } else { heldSteps = 0 }
        if dir == .up || dir == .down { lastVerticalMove = now }
        if heldSteps >= 3, dir == .up || dir == .down {
            for _ in 0..<2 {
                guard let f = focus, case .cell(let next) = live.neighbour(row: f.row, cell: f.cell, dir: dir) else { break }
                focus = next
            }
            if let f = focus { live.focused(row: f.row) }
        }
        guard let current = focus else { return }
        let here = cell(current)
        // **A programme longer than the screen pages the view, not the programme.** Right on a cell that runs past the
        // right edge shows the next stretch of it; only once its end is on screen does right step to the next programme.
        // Without this a day-long block without guide data jumped straight into the next day.
        if let here {
            if dir == .right, Int(here.endMin) > scrollMin + viewportMinutes { page(by: 1); return }
            if dir == .left, Int(here.startMin) < scrollMin, scrollMin > 0 { page(by: -1); return }
        }
        switch live.neighbour(row: current.row, cell: current.cell, dir: dir) {
        case .cell(var next):
            // Up/down keep the time on screen: when the core's cell lies outside the view (it holds the time where the long
            // programme began), take the cell under the view's left edge on that row instead.
            if dir == .up || dir == .down, let here, let target = cell(next), !visible(target) {
                let origin = here.start - Int64(here.startMin) * 60_000
                if let at = live.focusAt(row: next.row, at: origin + Int64(scrollMin) * 60_000) { next = at }
            }
            focus = next
            if dir == .up || dir == .down { live.focused(row: next.row) }
            revealFocus()
        case .paged(let row, let at):
            if let there = live.focusAt(row: row, at: at) { focus = there; revealFocus() }
        case .edge:
            // Top edge of the grid: up goes to the chips (the system would skip them for the tab bar).
            if dir == .up { firstChipFocused = true }
        }
    }

    private func guideRow(_ at: LiveFocus) -> LiveGuideRow? {
        let rows = live.guideRows
        return Int(at.row) < rows.count ? rows[Int(at.row)] : nil
    }

    private func cell(_ at: LiveFocus) -> LiveGuideCell? {
        guard let cells = guideRow(at)?.cells, Int(at.cell) < cells.count else { return nil }
        return cells[Int(at.cell)]
    }

    private func visible(_ cell: LiveGuideCell) -> Bool {
        Int(cell.endMin) > scrollMin && Int(cell.startMin) < scrollMin + viewportMinutes
    }

    /// Moves the view by one screen of time (less one step, so a bit of the last stretch stays in sight).
    private func page(by sign: Int) {
        let step = max(TVLiveSpec.shiftMinutes, (viewportMinutes / TVLiveSpec.shiftMinutes - 1) * TVLiveSpec.shiftMinutes)
        let target = max(0, scrollMin + sign * step)
        // Turning the page is a move too: the focus stays with the stretch now on screen when the programmes arrive.
        if let at = focus, let cell = cell(at) {
            let minute = max(Int(cell.startMin), target)
            focus = live.focusAt(row: at.row, at: cell.start + Int64(minute - Int(cell.startMin)) * 60_000) ?? at
        }
        withAnimation(reduceMotion ? Theme.fadeReduced : Theme.focusAnimation) { scrollMin = target }
    }

    /// Keeps the focused cell inside the visible minutes: left/right shift in 30-minute steps.
    private func revealFocus() {
        guard let focus, let cell = cell(focus) else { return }
        var target = scrollMin
        // A programme already partly in view stays where it is (its title is drawn at the left edge); only one wholly
        // left of the view brings its start back.
        while Int(cell.endMin) <= target { target -= TVLiveSpec.shiftMinutes }
        while Int(cell.startMin) >= target + viewportMinutes { target += TVLiveSpec.shiftMinutes }
        target = max(0, target)
        if target != scrollMin { withAnimation(reduceMotion ? Theme.fadeReduced : Theme.focusAnimation) { scrollMin = target } }
    }

    private func activate() {
        guard let focus else { return }
        switch live.activate(row: focus.row, cell: focus.cell) {
        case .tune(let id): live.select(id); onTune()
        case .detail(let detail): detailPage = detail
        case .nothing:
            // A channel without guide data still plays: Select tunes it at once.
            if let row = guideRow(focus) { live.select(row.channelId); onTune() }
        }
    }

    @ViewBuilder
    private var menu: some View {
        if let menuFor, let channel = live.rowsById[menuFor.channelId]?.channel {
            ForEach(live.channelMenu(channel), id: \.action) { entry in
                Button(entry.label, role: entry.action == .hide ? .destructive : nil) { perform(entry.action, channel, at: menuFor) }
            }
        }
    }

    private func perform(_ action: LiveChannelAction, _ channel: LiveChannelCard, at held: HeldCell) {
        switch action {
        case .tune: live.select(channel.id); onTune()
        case .favourite: live.toggleFavourite(channel.id)
        case .info:
            let rows = live.guideRows
            if let row = liveGuidePlace(of: held.channelId, drawnAt: held.row, in: rows),
               let cell = rows[row].cells.firstIndex(where: { $0.start == held.start }),
               let detail = live.detail(row: UInt32(row), cell: UInt32(cell)) { detailPage = detail }
        case .programme:
            guard let place = liveGuidePlace(of: held.channelId, drawnAt: held.row, in: live.guideRows) else { return }
            let row = UInt32(place)
            focus = live.focusAt(row: row, at: Int64(live.window?.window.now ?? 0)) ?? LiveFocus(row: row, cell: 0)
            revealFocus()
        case .hide: live.hide(channel.id)
        // Not offered here: "Sender bearbeiten" stands in the profile.
        case .edit: break
        }
    }
}

/// The cell a menu was opened on: its channel, the row it was drawn at and the start of its programme.
private struct HeldCell: Equatable {
    let channelId: String
    let row: Int
    let start: Int64?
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
            // While it airs the meta line already ends with the time left; the time in front would say it twice.
            Text((detail.airing ? [detail.metaText] : [detail.timeText, detail.metaText]).filter { !$0.isEmpty }.joined(separator: " · ")).font(Theme.small).foregroundStyle(Theme.fontVeryQuiet)
            if let overview = detail.overview { Text(overview).font(Theme.body).foregroundStyle(Theme.fontQuiet).lineLimit(6).frame(maxWidth: TVSpec.messageWidth, alignment: .leading) }
            Button(action: tune) { Text(detail.tuneLabel) }.buttonStyle(.tv())
                .padding(.top, Theme.spacingAboveButtons)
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
            // The chips stand at the edges and the button in the middle: without the section Down from a chip finds nothing (F-302).
            .focusSection()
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
        HStack(alignment: .top, spacing: SwiftlyTokens.TV.Spacing.xl + SwiftlyTokens.TV.Spacing.xs) {
            TVSearchKeyboard(term: $term, focus: focus, placeholder: String(localized: "Sender oder Sendung"))
                .focusSection()
            ScrollView {
                LazyVStack(alignment: .leading, spacing: SwiftlyTokens.TV.Spacing.xs) {
                    if term.isEmpty {
                        EmptyView()
                    } else if live.searchRows.isEmpty && live.hits.airing.isEmpty && live.hits.later.isEmpty {
                        // While the channels still load the column stays empty; the hits follow by themselves.
                        if !live.hits.waiting {
                            SwiftlyStatusPage(symbol: "magnifyingglass", title: "Nichts gefunden für „\(term)“.",
                                              primary: ("Suche löschen", { close() }))
                                .fixedSize(horizontal: false, vertical: true)
                        }
                    } else {
                        ForEach(live.searchRows, id: \.channel.id) { row in
                            resultRow(nil, "\(row.channel.number)  \(row.channel.name)", row.now?.title, accent: false) { tune(row.channel.id) }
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
            // Both columns take the focus as a whole, there and back: a single hit stands above the keys (F-466).
            .focusSection()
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
                    Text(meta).font(Theme.small).tvRowInk(accent ? Theme.accent : Theme.fontVeryQuiet, quiet: true).lineLimit(1)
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
    let model: AppModel
    @FocusState private var focused: String?
    var done: () -> Void

    var body: some View {
        let channels = live.allForEdit().sorted { $0.number.localizedStandardCompare($1.number) == .orderedAscending }
        let shows = liveEditShows(live.page, hasChannels: !channels.isEmpty)
        VStack(alignment: .leading, spacing: SwiftlyTokens.TV.Spacing.sm) {
            Text("Sender bearbeiten").font(Theme.titleLarge).foregroundStyle(Theme.font)
            Text(live.favouritesOnServer ? "Ausgeblendete Sender fehlen überall, auch beim Umschalten. Gilt nur auf diesem Apple TV."
                 : "Favoriten gelten nur auf diesem Apple TV. Ausgeblendete Sender fehlen überall, auch beim Umschalten.")
                .font(Theme.small).foregroundStyle(Theme.fontQuiet)
            switch shows {
            case .channels: list(channels)
            case .loading:
                SwiftlySkeletonRows(.plain, count: 6, rowHeight: Theme.chipHeight, gap: SwiftlyTokens.TV.Spacing.xs, corner: TVSpec.corner,
                                    fill: Theme.area, focusable: true, label: Text("Wird aktualisiert"))
            case .empty(let notice):
                TVLiveNotice(title: notice.title, detail: notice.text, action: (notice.actionLabel, { live.refreshList() }))
            case .failed(let trouble):
                SwiftlyStatusPage.serverDived(model, trouble: trouble, retry: { live.refreshList() })
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
            }
        }
        .padding(Theme.edgePage)
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
        .background(Theme.reason.ignoresSafeArea())
        .onExitCommand(perform: done)
        .onAppear { live.edit(true) }
        .onDisappear { live.edit(false) }
        // The channels may come after the page: the focus then goes to the first row, from wherever it waited.
        .task(id: shows == .channels) {
            guard shows == .channels else { return }
            try? await Task.sleep(for: .milliseconds(50))
            focused = channels.first?.id
        }
    }

    private func list(_ channels: [LiveChannelCard]) -> some View {
        let hidden = Set(live.hidden.map(\.id))
        return ScrollView {
            LazyVStack(alignment: .leading, spacing: SwiftlyTokens.TV.Spacing.xs) {
                ForEach(channels, id: \.id) { channel in
                    HStack(spacing: SwiftlyTokens.TV.Spacing.sm) {
                        Text("\(channel.number)  \(channel.name)").font(Theme.tile).foregroundStyle(Theme.font).lineLimit(1)
                        Spacer()
                        Button { live.setFavourite(channel.id) } label: { Text("Favorit") }
                            .accessibilityLabel(Text("Favorit, \(channel.name)"))
                            .buttonStyle(.tvChip(selected: channel.favourite))
                            .focused($focused, equals: channel.id)
                        Button { live.setHidden(channel.id, !hidden.contains(channel.id)) } label: { Text("Sichtbar") }
                            .accessibilityLabel(Text("Sichtbar, \(channel.name)"))
                            .buttonStyle(.tvChip(selected: !hidden.contains(channel.id)))
                    }
                }
            }
            .padding(.vertical, SwiftlyTokens.TV.Spacing.xs)
            // The system's bars lay over the "Sichtbar" chips (SP-221): the scroll indicator, and the fast-scroll bar a long list
            // gets on quick swipes. The switch keeps that one away from the edge swipe, but a run of swipes still brings it
            // (see `FastScrollBarSwitch`); so the list reaches to the screen's margin and the bar stands there, beside the chips.
            .padding(.trailing, Theme.edgePage)
            .background(FastScrollBarSwitch(hidden: true, systemBarShown: .constant(false)))
        }
        .scrollIndicators(.never)
        .padding(.trailing, -Theme.edgePage)
    }
}

/// A row of the day box: quiet at rest, the selected day in primary text, the focused row white with dark text (design).
private struct DayRowStyle: ButtonStyle {  // lint-components: allow tv focus style, package tv mode pending
    let selected: Bool
    func makeBody(configuration: Configuration) -> some View { EntryBody(configuration: configuration, selected: selected) }
    private struct EntryBody: View {
        let configuration: ButtonStyleConfiguration
        let selected: Bool
        @Environment(\.isFocused) private var focus
        var body: some View {
            // Weight stays fixed so the text width never jumps; colour carries the state.
            configuration.label
                .font(.app(size: 30, weight: .semibold))  // lint-components: allow tv type role pending (Design)
                .foregroundStyle(focus ? Color.black : (selected ? Theme.font : Theme.fontQuiet))
                .padding(.horizontal, SwiftlyTokens.TV.Spacing.md)
                .frame(height: 72)
                .frame(maxWidth: .infinity, alignment: .leading)
                .background(focus ? Color.white : Color.clear, in: RoundedRectangle(cornerRadius: Theme.corner, style: .continuous))
                .animation(Theme.focusAnimation, value: focus)
        }
    }
}



private extension View {
    /// The guide as one button (no look of its own: the focused cell is drawn by the grid).
    func wrappedAsGridButton(press: @escaping () -> Void) -> some View {
        Button(action: press) { self }.buttonStyle(.bare)
    }
}
