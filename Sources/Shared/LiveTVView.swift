import JellyfinKit
import SwiftUI
#if canImport(SwiftlyCore) && os(iOS)
import SwiftlyCore
import SwiftlyDesign

/// **The Live TV tab (iPhone, iPad).** The core decides every state, row, group title and word; this view draws
/// the list "Jetzt läuft" (iPhone, narrow iPad; the full guide grid is a subpage behind the chip "Programm") or the guide grid (wide iPad) and forwards intents. No bars, no LIVE
/// badge: the time left is the core's text ("noch 23 Min").
struct LiveTVView: View {
    let model: AppModel
    @Environment(\.wide) private var wide
    /// False while another section is in front of this one.
    @Environment(\.sectionActive) private var inFront
    @State private var store: LiveStore?
    /// The programme sheet (L4). `detail` stays set while the sheet slides out, so its content never empties mid-way.
    @State private var detail: LiveCellDetail?
    @State private var detailOpen = false
    /// The same card for a cell of the pushed guide grid: it hangs on the grid's own layer, a sheet on the page under the pushed
    /// grid came up only after "back" (iPhone).
    @State private var gridDetailOpen = false
    /// The pushed subpages of the tab: a channel's programme (L5) and "Sender bearbeiten" (L7).
    @State private var page: LiveChannelPageRef?
    @State private var editing = false
    @State private var daySheet = false
    /// Height of the rows the page fixes under its title (chips, time rail, status line): the veil hangs down over them.
    @State private var belowHeight: CGFloat = 0
    /// The time segment on screen in the portrait list (`nil` = "Jetzt"); the tick's UTC ms from the core's ruler.
    @State private var slot: Int64?
    @State private var accountSwitch = false
    /// The guide grid pushed as a subpage (chip "Programm").
    @State private var gridOpen = false
    @Environment(\.tabStillTimes) private var anotherTime
    /// Width of the page content itself (not the device): a narrow iPad window gets the list, not the guide grid.
    @State private var contentWidth: CGFloat = 0
    private var tightGuide: Bool { wide && contentWidth > 0 && contentWidth < SwiftlyTokens.Size.guideGridMinWidth }

    var body: some View {
        ZStack(alignment: .top) {
            Theme.reason.ignoresSafeArea()
            if let store {
                if wide && !tightGuide { gridPage(store) } else { listPage(store) }
            }
        }
        // The full guide grid on demand: the chip "Programm" pushes it as a subpage (the phone never turns for it).
        .navigationDestination(isPresented: $gridOpen) {
            if let store {
                Subpage(title: String(localized: "Programm"), back: { gridOpen = false }) {
                    LiveGuideGrid(store: store, openDetail: { detail = $0; gridDetailOpen = true }, showChannel: { page = LiveChannelPageRef(id: $0) },
                                  editChannels: { editing = true }, portrait: true)
                }
                // The page under this one goes away as it opens; without its own hold the guide's clock stood still here.
                .onAppear { store.startObserving("grid"); store.open(guide: "grid") }
                .onDisappear { store.close(guide: "grid"); store.stopObserving("grid") }
                .onChange(of: inFront) { _, now in if now { store.open(guide: "grid") } else { store.close(guide: "grid") } }
                .showsChannelList("grid", host: store)
                .swiftlySheet(opened: $gridDetailOpen) { [detail, store] in
                    if let detail {
                        LiveDetailBody(detail: detail, progress: detail.airing ? store.row(of: detail.channelId)?.progress.map(Double.init) : nil) {
                            store.select(detail.channelId); gridDetailOpen = false
                        }
                    }
                }
            }
        }
        .onGeometryChange(for: CGFloat.self) { $0.size.width } action: { width in
            if abs(width - contentWidth) > 0.5 { contentWidth = width }
        }
        .task(id: model.session?.accountKey) { store = LiveStore.shared(app: model) }
        .task(id: store != nil) { if let store { store.startObserving("page"); store.open(guide: "page") } }
        .onDisappear { store?.close(guide: "page"); store?.stopObserving("page") }
        // The page stays built behind the other sections, so coming back is no new appearance: a guide that failed while the
        // server was away is asked for again here (F-42 b).
        .onChange(of: inFront) { _, now in
            guard let store, !gridOpen else { return }
            if now { store.open(guide: "page") } else { store.close(guide: "page") }
        }
        .showsChannelList("page", host: store)
        // A second tap on the tab: to the top (`toTop`) and the time row back to "Jetzt".
        .onChange(of: anotherTime) { _, _ in withAnimation(SwiftlyMotion.resolve(SwiftlyMotion.select, reduceMotion: Theme.motionReduced)) { slot = nil } }
        #if DEBUG
        .task(id: store != nil) { await debugHooks() }
        .task(id: store != nil) { await gateHooks() }
        .onAppear {
            // Gate snapshots (no launch arguments in a hosted test): the test sets `LiveDebug.gate` before it renders.
            if LiveDebug.gate == "menu" { daySheet = true }
        }
        #endif
        // Subpages are pushed in the tab's stack like a series' season, with the app's back arrow.
        .navigationDestination(item: $page) { ref in
            if let store { LiveChannelPage(store: store, channelId: ref.id) { show($0) } }
        }
        .navigationDestination(isPresented: $editing) {
            if let store { LiveEditChannels(store: store) }
        }
        // The bar of the root pages.
        .sectionBar()
        // The app's own sheets lie over the bar, so they hang after it.
        // The values are captured when this body runs: read lazily from the sheet's own pass, `detail` came back nil and the
        // card opened empty (iPad, a tap on a later programme in the grid).
        .swiftlySheet(opened: $detailOpen) { [detail, store] in
            if let detail, let store {
                LiveDetailBody(detail: detail, progress: detail.airing ? store.row(of: detail.channelId)?.progress.map(Double.init) : nil) {
                    store.select(detail.channelId); detailOpen = false
                }
            }
        }
        #if DEBUG
        .overlay {
            // Gate cell "context": a hosted snapshot cannot draw the system long-press menu, so the same entries
            // (`LiveChannelActions`, the one the rows and grid cells use) stand in a card over the first channel.
            if LiveDebug.gate == "context", let store, let row = store.channelRows.first {
                VStack(alignment: .leading, spacing: SwiftlyTokens.Spacing.md) {
                    LiveChannelActions(store: store, row: row, info: { _ in }, program: { _ in }, edit: {})
                }
                .font(Theme.small).foregroundStyle(Theme.font)
                .padding(SwiftlyTokens.Spacing.lg).frame(maxWidth: 300, alignment: .leading)
                .swiftlyGlass(.menue, in: RoundedRectangle(cornerRadius: Theme.cornerCard, style: .continuous))
                .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .center)
                .allowsHitTesting(false)
            }
        }
        #endif
        .overlay {
            if let store {
                SwiftlySheet(opened: $daySheet, title: "\(store.guideVm.daySheetTitle())", entries: store.days,
                               label: { $0.title },
                               isSelected: { $0.dayStartUtcMs == store.shownDay?.dayStartUtcMs },
                               select: { store.day($0); daySheet = false })
            }
        }
    }

    private func show(_ shown: LiveCellDetail) {
        detail = shown
        detailOpen = true
    }

    // MARK: Portrait list: a TabPage like Start and Search; the page brings only its rows and its search field.

    private func listPage(_ store: LiveStore) -> some View {
        // No magnifier here (decision 02.12.): channels and programmes are found by the normal Search page.
        // The top glow like Start: the first channel's logo colour, else Start's first picture.
        let glow = store.channelRows.first?.channel.logo.flatMap { URL(string: $0.url) } ?? StartGlow.image
        return TabPage(Text("Live TV"), model: model, order: store.activeGroup, staysInside: true, titleless: true, glowImage: glow, glowError: isError(shownPage(store)),
                trailing: { EmptyView() }, below: { _ in
            // The page's fixed rows under the title (A1).
            VStack(alignment: .leading, spacing: 0) {
                chipRow(store, days: false, gridChip: true)
                if case .rows(let rows) = shownPage(store) {
                    timeRail(rows).padding(.top, SwiftlyTokens.Spacing.sm)
                    statusLine(rows)
                }
            }
            .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { belowHeight = $0 }
        }, content: {
            ScrollView {
                pageContent(store)
            }
            .onScrollTargetVisibilityChange(idType: String.self) { ids in
                store.visibleChannelRows(ids)
            }
            .swiftlyNoScrollBars()
            .scrollDismissesKeyboard(.interactively)
            .accountSwitchFade(model: model, ready: true, change: $accountSwitch)
            #if DEBUG
            .modifier(LiveGuideScrollHook())
            #endif
            .swiftlyRefreshable { store.refreshAll() }
        })
        .modifier(AnnounceOnError(failed: isError(shownPage(store)), title: String(localized: "Live TV konnte nicht geladen werden")))
        // The header carries chips, time rail and status line: the veil hangs down over them by their height, as on the iPad's
        // Filme and Serien (`headerHasRows`). With a reach of 24 pt the rows of the list read through the chips (prüfer 14.12.).
        .environment(\.swiftlyTopVeilReach, max(SwiftlyTokens.Spacing.xl, belowHeight))
    }

    /// The body of the list page: one switch over the core's page state, nothing decided here.
    @ViewBuilder
    private func pageContent(_ store: LiveStore) -> some View {
        switch shownPage(store) {
        case .loading:
            SwiftlySkeletonRows(.channel, count: 8, fill: Theme.area, edge: Theme.margin(wide: false),
                                label: Text("Wird aktualisiert"))
        case .rows(let rows):
            let byId = store.rowsById
            LazyVStack(spacing: 0) {
                ForEach(Array(rows.sections.enumerated()), id: \.offset) { _, section in
                    if let title = section.title { LiveListHeader(text: title) }
                    ForEach(section.channelIds, id: \.self) { id in
                        if let row = byId[id] { portraitRow(row, store).id(id) }
                    }
                }
            }
            .scrollTargetLayout()
            // A later time: the rows cross-fade in place (`motion.standard`); the scroll position stays.
            .animation(SwiftlyMotion.resolve(SwiftlyMotion.select, reduceMotion: Theme.motionReduced), value: slot)
        case .search(let results):
            LiveSearchResults(store: store, results: results, open: { show($0) })
        case .noSearchHits:
            wholePage(store, shownPage(store))
                .containerRelativeFrame(.vertical, alignment: .top) { height, _ in height * 0.6 }
        case .empty, .allHidden, .offline, .error:
            wholePage(store, shownPage(store))
                .containerRelativeFrame(.vertical)
                .padding(.bottom, wide ? 0 : Theme.stripHeight)
        }
    }

    /// "Jetzt" and the next full hours (the core's rail) in the app's segmented control, chip-round.
    private func timeRail(_ rows: LivePageRows) -> some View {
        let labels = Dictionary(rows.rail.compactMap { stop in stop.at.map { ($0, stop.title) } }, uniquingKeysWith: { a, _ in a })
        let jetzt = rows.rail.first { $0.at == nil }?.title ?? ""
        // The app's segmented control in the chips' shape (capsule), so the strip is as round as the chips above it.
        return AppParts.segments(options: rows.rail.map { $0.at ?? 0 }, value: slot ?? 0,
                        title: { $0 == 0 ? jetzt : labels[$0] ?? "" },
                        choose: { slot = $0 == 0 ? nil : $0 }, fill: true, round: true)
            .accessibilityIdentifier("live-time-rail")
    }

    /// The chip row keeps its height while the page is still loading, so the grid below never moves when the groups arrive;
    /// a loaded server without groups gives the row up.
    @ViewBuilder
    private func chipRow(_ store: LiveStore, days: Bool, dayFirst: Bool = false, gridChip: Bool = false) -> some View {
        if noChannelsToChoose(shownPage(store)) {
            // "Keine Sender" / all hidden (A20): no group or day to choose, so no "Alle Sender" over the empty page.
            EmptyView()
        } else if store.groups.isEmpty {
            if case .loading = store.page {
                Color.clear.frame(height: SwiftlyTokens.Size.chipHeight).accessibilityHidden(true)
                    .padding(.top, SwiftlyTokens.Spacing.md)
            }
        } else {
            chips(store, days: days, dayFirst: dayFirst, gridChip: gridChip).frame(minHeight: SwiftlyTokens.Size.chipHeight)
                .padding(.top, SwiftlyTokens.Spacing.md)
        }
    }

    private func chips(_ store: LiveStore, days showDays: Bool, dayFirst: Bool = false, gridChip: Bool = false) -> some View {
        @ViewBuilder var dayChip: some View {
            if showDays, store.days.count > 1, let shown = store.shownDay {
                AppParts.chip(shown.title, symbol: "calendar") { daySheet = true }
                    .accessibilityIdentifier("live-day")
            }
        }
        return ScrollView(.horizontal) {
            HStack(spacing: SwiftlyTokens.Spacing.sm) {
                // The full guide grid on demand, as a pushed subpage.
                if gridChip { AppParts.chip(String(localized: "Programm"), symbol: "square.grid.2x2") { gridOpen = true }.accessibilityIdentifier("live-grid") }
                // The day (core `days`, ready titles): a chip that opens the app's choice sheet, only beside the guide grid.
                // Portrait (design "B Raster"): it stands before the groups; landscape keeps it after them.
                if dayFirst { dayChip }
                ForEach(store.groups, id: \.id) { group in
                    AppParts.chip(group.title, symbol: group.id == "favourites" ? "star" : nil, selected: group.id == store.activeGroup) { store.group(group.id) }
                }
                if !dayFirst { dayChip }
            }
            .padding(.horizontal, Theme.margin(wide: wide))
        }
        .swiftlyNoScrollBars()
        // The header pads its content; the chips scroll from screen edge to screen edge.
        .padding(.horizontal, -Theme.margin(wide: wide))
    }

    /// The guide's state in one quiet line under the time row (the `DisturbHint` level, no banner block).
    @ViewBuilder
    private func statusLine(_ rows: LivePageRows) -> some View {
        // The line's height is reserved while there is no text yet, so the rows below do not jump when it arrives.
        ZStack(alignment: .leading) {
            Text(verbatim: " ").font(Theme.small).hidden()
            if let line = rows.status {
                HStack(spacing: SwiftlyTokens.Spacing.sm) {
                    Text(verbatim: line.text).foregroundStyle(Theme.fontQuiet)
                    if let label = line.refreshLabel, let store {
                        Button(label) { store.refreshAll() }
                            .buttonStyle(Theme.PressButton())
                            .foregroundStyle(Theme.font)
                    }
                }
                .font(Theme.small)
                .transition(.opacity)
            }
        }
        .padding(.top, SwiftlyTokens.Spacing.sm)
        .swiftlyAnimation(SwiftlyMotion.quick, value: rows.status?.text)
    }

    // MARK: Rows

    private func portraitRow(_ row: LiveChannelRow, _ store: LiveStore) -> some View {
        Button { tap(row, store) } label: {
            LivePortraitRow(row: row, store: store, slot: slot, current: store.lastChannel?.id == row.channel.id)
        }
        .buttonStyle(Theme.PressRow())
        .accessibilityIdentifier("live-row")
        .swiftlyContextMenu { LiveChannelActions(store: store, row: row, info: { show($0) }, program: { page = LiveChannelPageRef(id: $0) }, edit: { editing = true }) }
    }

    /// On air: tune, like any title opens its player. A later time: what the core says for that cell (the sheet).
    private func tap(_ row: LiveChannelRow, _ store: LiveStore) {
        guard let slot else { store.select(row.channel.id); return }
        guard let index = store.guideRows.firstIndex(where: { $0.channelId == row.channel.id }),
              let cell = store.programmes(of: row.channel.id, at: slot).now,
              let at = store.guideRows[index].cells.firstIndex(of: cell)
        else { return }
        switch store.activate(row: UInt32(index), cell: UInt32(at)) {
        case .tune(let id): store.select(id)
        case .detail(let shown): show(shown)
        case .nothing: break
        }
    }

    /// Whole-page states in the app's `EmptyState`; every one has its way out (the core says which).
    @ViewBuilder
    private func wholePage(_ store: LiveStore, _ state: LivePageState) -> some View {
        switch state {
        case .empty(let notice), .allHidden(let notice), .noSearchHits(let notice):
            let symbol: String = switch notice.kind {
            case .group, .noChannels: "tv"
            case .allHidden: "eye.slash"
            case .noSearchHits: "magnifyingglass"
            }
            let action = (title: LocalizedStringKey(notice.actionLabel), perform: { act(notice.action, store) })
            if notice.actionQuiet {
                // The calm way out ("Aktualisieren", "Suche löschen") as a secondary button, not an accent link: the
                // page has nothing else to press, so a link read as an afterthought.
                SwiftlyStatusPage(symbol: symbol, verbatimTitle: notice.title, verbatimText: notice.text, secondary: action)
            } else {
                SwiftlyStatusPage(symbol: symbol, verbatimTitle: notice.title, verbatimText: notice.text, primary: action)
            }
        case .offline(let trouble), .error(let trouble):
            // The app's whole-page error page (`TroublePage`), by cause like on Start and Search.
            SwiftlyStatusPage.serverDived(model, trouble: trouble.kind.appTrouble, retry: { store.refreshAll() })
        case .loading, .rows, .search:
            EmptyView()
        }
    }

    /// The page has no channel to show at all (none on the server, or the user hid every one): the chips have nothing to filter.
    private func noChannelsToChoose(_ page: LivePageState) -> Bool {
        switch page {
        case .empty(let notice): notice.kind == .noChannels
        case .allHidden: true
        default: false
        }
    }

    private func isError(_ page: LivePageState) -> Bool {
        if case .error = page { return true }
        return false
    }

    private func act(_ action: LivePageNoticeAction, _ store: LiveStore) {
        switch action {
        case .showAllChannels: store.group("all")
        case .editChannels: editing = true
        case .refresh: store.refreshAll()
        case .clearSearch: store.search("")
        }
    }

    // MARK: Landscape: the guide grid with one slim header row

    /// `portrait`: the guide as in the design "Hochformat B" (channel label over its programme tiles, tab bar stays).
    private func gridPage(_ store: LiveStore, portrait: Bool = false) -> some View {
        // The page frame like every tab root (title row, chips below), the grid as its content (it scrolls on its own).
        // The top glow like Start, Movies, Series and Search: its colour
        // comes from the first channel's logo (programmes carry no picture), else from Start's first picture.
        let glow = store.channelRows.first?.channel.logo.flatMap { URL(string: $0.url) } ?? StartGlow.image
        return TabPage(Text("Live TV"), model: model, bottom: portrait ? nil : 0, titleless: true,
                glowImage: glow, glowError: isError(shownPage(store)),
                trailing: { EmptyView() },
                below: { _ in
                    VStack(alignment: .leading, spacing: 0) {
                        chipRow(store, days: true, dayFirst: portrait)
                        if case .rows(let rows) = shownPage(store) { statusLine(rows) }
                    }
                },
                content: {
                    Group {
                        let state = shownPage(store)
                        switch state {
                        case .loading where portrait:
                            SwiftlySkeletonRows(.channel, count: 8, fill: Theme.area, edge: Theme.margin(wide: false),
                                                label: Text("Wird aktualisiert"))
                        case .loading: SwiftlySkeletonGrid(perMinute: LiveGuideSpec.perMinute, gap: LiveGuideSpec.gap, rowHeight: LiveGuideSpec.row,
                                                            ruler: LiveGuideSpec.ruler, column: LiveGuideSpec.column,
                                                            tileCorner: Theme.corner, fill: Theme.area, label: Text("Wird aktualisiert"))
                        case .empty, .allHidden, .noSearchHits, .offline, .error:
                            // The status page centres itself in the room like the other tab pages' empty states; when its
                            // words outgrow a short room it scrolls on its own (`.page` placement). Wrapped in a ScrollView
                            // it got an unbounded height and hung under the header.
                            wholePage(store, state).frame(maxWidth: .infinity, maxHeight: .infinity)
                        case .rows, .search:
                            LiveGuideGrid(store: store, openDetail: { show($0) }, showChannel: { page = LiveChannelPageRef(id: $0) },
                                          editChannels: { editing = true }, portrait: portrait)
                        }
                    }
                    .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .top)
                    #if DEBUG
                    .modifier(LiveGuideScrollHook())
                    #endif
                })
        .transition(.opacity)
    }

    // MARK: States (core) and their proof overrides

    /// The core's page, or in a debug build the page of the state a proof asks for (`-SwiftlyLiveState`, the gates).
    private func shownPage(_ store: LiveStore) -> LivePageState {
        #if DEBUG
        if let forced = LiveDebug.list { return store.page(forcing: forced, LiveDebug.guide) }
        #endif
        return store.page
    }

    #if DEBUG
    /// Gate cells of the filled guide (`Tests/GatesIOS`, no launch arguments in a hosted test): once the seeded guide is on screen
    /// the subpage cells push the channel page or "Sender bearbeiten", the "later" cell moves the time row one hour on.
    private func gateHooks() async {
        guard let store, let gate = LiveDebug.gate, ["channel", "edit", "later"].contains(gate) else { return }
        for _ in 0..<120 where store.channelRows.isEmpty || store.window == nil { try? await Task.sleep(for: .milliseconds(250)) }
        switch gate {
        case "channel": if let first = store.channelRows.first { page = LiveChannelPageRef(id: first.channel.id) }
        case "edit": editing = true
        default:
            if case .rows(let rows) = store.page {
                let hours = rows.rail.compactMap(\.at)
                if let at = hours.dropFirst().first ?? hours.first { slot = at }
            }
        }
    }

    /// Proof hooks (no UI automation in this project): `-SwiftlyLiveSlot <n>` (n-th later
    /// hour), `-SwiftlyLivePush page|edit|grid|detail` (channel page of the first channel, edit page, programme sheet).
    private func debugHooks() async {
        let args = ProcessInfo.processInfo.arguments
        func value(_ name: String) -> String? {
            args.firstIndex(of: name).flatMap { args.indices.contains($0 + 1) ? args[$0 + 1] : nil }
        }
        guard let store else { return }
        try? await Task.sleep(for: .seconds(4))
        if let n = value("-SwiftlyLiveSlot").flatMap(Int.init) {
            if case .rows(let rows) = store.page {
                let hours = rows.rail.compactMap(\.at)
                if hours.indices.contains(n - 1) { slot = hours[n - 1] }
            }
        }
        if let push = value("-SwiftlyLivePush"), let first = store.channelRows.first {
            switch push {
            case "page": page = LiveChannelPageRef(id: first.channel.id)
            case "edit": editing = true
            case "day": daySheet = true
            case "grid": gridOpen = true
            default: if let shown = store.nowInfo(first.channel.id) { show(shown) }
            }
        }
    }
    #endif
}

#if DEBUG
/// `-SwiftlyLiveState loading|empty|none|hidden|failed|offline|stale|back` shows that state of the core's list.
enum LiveDebug {
    /// Set by `Tests/GatesIOS` before it renders a cell: loading|empty|error|offline (forced list states), search|menu, channel|edit|later
    /// (subpages and a later hour of the filled guide), context (the long-press menu entries in a card), filled (the seeded guide as it is; nil outside the gate).
    nonisolated(unsafe) static var gate: String?
    static var list: LiveListView? {
        let args = ProcessInfo.processInfo.arguments
        var name: String?
        if let at = args.firstIndex(of: "-SwiftlyLiveState"), args.indices.contains(at + 1) { name = args[at + 1] }
        switch gate {
        case "loading": name = "loading"
        case "empty": name = "empty"
        case "error": name = "failed"
        case "offline": name = "offline"
        default: break
        }
        guard let name else { return nil }
        switch name {
        case "loading": return .loading
        case "empty": return .emptyGroup
        case "none": return .noChannels
        case "hidden": return .allHidden
        case "failed": return .failed(failure: .server)
        case "offline": return .offline(since: 0)
        case "stale": return .stale(failure: .server)
        case "back": return .backOnline
        default: return nil
        }
    }
    static var guide: LiveGuideState? {
        switch list {
        case .offline: .offline(hasCache: true, fetched: 0)
        case .stale: .stale(fetched: 0, failure: .server)
        default: nil
        }
    }
}
#endif

extension LivePageTroubleKind {
    /// The app's error page for the core's cause.
    var appTrouble: Trouble {
        switch self {
        case .unreachable: .unreachable
        case .unreadable: .unreadable
        case .server: .server
        }
    }
}

extension LiveDayChip: @retroactive Identifiable {
    public var id: Int64 { dayStartUtcMs }
}

extension LiveCellDetail: @retroactive Identifiable {
    public var id: String { channelId + title + timeText }
}

/// The long-press menu of one channel: the entries, their words and icons are the core's (`channelMenu`), the same on every system.
struct LiveChannelActions: View {
    let store: LiveStore
    let row: LiveChannelRow
    var info: (LiveCellDetail) -> Void
    var program: (String) -> Void
    /// Opens "Sender bearbeiten", where a hidden channel is shown again.
    var edit: () -> Void
    var body: some View {
        ForEach(store.channelMenu(row), id: \.action) { entry in
            Button { perform(entry.action) } label: { Label { Text(verbatim: entry.label) } icon: { Image(icon: entry.symbol) } }
        }
    }
    private func perform(_ action: LiveChannelAction) {
        let id = row.channel.id
        switch action {
        case .tune: store.select(id)
        case .favourite: store.toggleFavourite(id)
        case .info: if let shown = store.nowInfo(id) { info(shown) }
        case .programme: program(id)
        case .hide: store.hide(id)
        case .edit: edit()
        }
    }
}

/// The block title of the portrait list ("Favoriten", "Alle Sender") and of the results: heading.rail (`Theme.rail`), like Search and the rail titles.
struct LiveListHeader: View {
    let text: String
    var body: some View {
        Text(verbatim: text).font(Theme.rail).tracking(Theme.lockRail).foregroundStyle(Theme.font)
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(.horizontal, Theme.margin(wide: false)).padding(.top, SwiftlyTokens.Spacing.lg).padding(.bottom, SwiftlyTokens.Spacing.sm)
            .accessibilityAddTraits(.isHeader)
    }
}

/// One channel of the portrait list: number, logo, title with the time left, the app's progress bar, "Danach".
// lint-components: allow own channel-row layout (number, logo, bar) of Live TV; the package has no channel-row mode yet
struct LivePortraitRow: View {
    let row: LiveChannelRow
    let store: LiveStore
    /// The chosen later time (UTC ms), `nil` = now.
    var slot: Int64?
    /// The channel that played last: row highlight and a semibold number, never the accent (selection is white).
    var current = false
    @Environment(\.dynamicTypeSize) private var typeSize
    @State private var textWidth: CGFloat = 0
    private var lines: Int { typeSize.isAccessibilitySize ? 2 : 1 }
    private var longNumber: Bool { row.channel.number.count > 3 }
    private var later: (now: LiveGuideCell?, next: LiveGuideCell?)? {
        slot.map { store.programmes(of: row.channel.id, at: $0) }
    }

    var body: some View {
        HStack(spacing: 0) {
            Text(row.channel.number).growing(12).monospacedDigit()
                .foregroundStyle(current ? Theme.font : Theme.fontVeryQuiet).fontWeight(current ? .semibold : .regular)
                .lineLimit(lines).minimumScaleFactor(longNumber ? 0.5 : 0.8)
                // Up to three digits end 8 before the logo. A longer number starts at the page margin instead of left of it: it
                // takes half of that gap and gets a little smaller.
                .frame(width: longNumber ? 48 - Theme.margin(wide: false) : 44, alignment: .trailing)
                .padding(.leading, longNumber ? Theme.margin(wide: false) : 0)
                .padding(.trailing, longNumber ? SwiftlyTokens.Spacing.xs : SwiftlyTokens.Spacing.sm)
            LiveLogoImage(channel: row.channel, serverURL: nil, width: 64, height: 40)
            VStack(alignment: .leading, spacing: SwiftlyTokens.Spacing.xs) { text }
                .onGeometryChange(for: CGFloat.self) { $0.size.width } action: { width in
                    if abs(width - textWidth) > 0.5 { textWidth = width }
                }
                .padding(.leading, SwiftlyTokens.Spacing.md).padding(.trailing, Theme.margin(wide: false))
                .frame(maxWidth: .infinity, alignment: .leading)
        }
        .frame(minHeight: 76)
        .background(current ? Theme.selected : .clear)
        // The list's hairline, starting at the text like the system's inset separators.
        .overlay(alignment: .top) { Rectangle().fill(Theme.line).frame(height: 1).padding(.leading, SwiftlyTokens.Spacing.xl * 5 + SwiftlyTokens.Spacing.sm + SwiftlyTokens.Spacing.xs) }
        .contentShape(Rectangle())
        .accessibilityElement(children: .combine)
        .accessibilityLabel(row.label)
    }

    @ViewBuilder private var text: some View {
        if let later {
            let texts = store.rowTexts(of: row.channel.id, at: slot)
            if let cell = later.now {
                Text(cell.title).growing(15, .semibold).foregroundStyle(Theme.font).lineLimit(lines)
                if let range = texts?.rangeText { line(range) }
                if let after = texts?.afterText { line(after) }
            } else { noData }
        } else if let now = row.now {
            let title = Text(verbatim: liveProgrammeName(title: now.title, episode: now.episodeTitle)).growing(15, .semibold).foregroundStyle(Theme.font)
            if let left = row.remainingText {
                let remaining = Text(left).growing(12).monospacedDigit().foregroundStyle(Theme.fontVeryQuiet)
                // Narrow window: the remaining time drops to its own line so the title keeps its width (and may use 2 lines).
                if textWidth > 0 && textWidth < SwiftlyTokens.Size.liveRowTightText {
                    VStack(alignment: .leading, spacing: SwiftlyTokens.Spacing.xs) {
                        title.lineLimit(2)
                        remaining
                    }
                } else {
                    HStack(alignment: .firstTextBaseline, spacing: SwiftlyTokens.Spacing.sm) {
                        title.lineLimit(lines)
                        Spacer(minLength: 0)
                        remaining.fixedSize()
                    }
                }
            } else {
                title.lineLimit(lines)
            }
            AppParts.bar(Double(min(1, max(0, row.progress ?? 0))), round: true)
            if let after = row.afterText { line(after) }
        } else { noData }
    }
    private func line(_ text: String) -> some View {
        Text(verbatim: text).growing(12).monospacedDigit().foregroundStyle(Theme.fontVeryQuiet).lineLimit(lines)
    }
    @ViewBuilder private var noData: some View {
        Text(verbatim: store.noData.title).growing(15, .semibold).foregroundStyle(Theme.fontQuiet).lineLimit(lines)
        Text(verbatim: store.noData.hint).growing(12).foregroundStyle(Theme.fontVeryQuiet).lineLimit(lines)
    }
}


/// **Home row "Läuft gerade"**, built like the "Weiterschauen" row (`Rail` + `Tile` in HomeView): `RailTitle` with
/// "Alle ›" to the Live TV tab, landscape tiles in the rail's sizes and corner, the progress bar on the tile's bottom
/// edge, title and quiet subline under it. The tile shows the channel logo freely on the tile surface (no live
/// picture: that would open a stream per tile). "Weiter auf <letzter Sender>" leads.
struct LiveNowShelf: View {
    let store: LiveStore?
    @Environment(\.wide) private var wide
    @Environment(\.sectionSelection) private var sectionSelection
    var body: some View {
        if let store, !store.homeRail.tiles.isEmpty {
            VStack(alignment: .leading, spacing: SwiftlyTokens.Spacing.md) {
                Button { sectionSelection?.wrappedValue = .liveTv } label: { RailTitle(name: store.homeRail.title, all: true) }
                    .buttonStyle(Theme.PressButton())
                    .padding(.horizontal, Theme.margin(wide: wide))
                ScrollView(.horizontal) {
                    LazyHStack(alignment: .top, spacing: Theme.tileSpacing) {
                        ForEach(store.homeRail.tiles, id: \.channel.id) { tile in
                            self.tile(store, channel: tile.channel, title: tile.title, sub: tile.sub, progress: tile.progress.map(Double.init))
                        }
                    }
                    .padding(.horizontal, Theme.margin(wide: wide))
                }
                .swiftlyNoScrollBars()
                // As in `Rail`: with large text the heading grows and pushes the tiles down, and the row cut off their second line.
                .swiftlyRailHoverRoom()
                .railPaging(.landscape(wide: wide))
            }
            .frame(height: Theme.railBlockHeight(landscape: true, wide: wide), alignment: .top)
        }
    }
    private func tile(_ store: LiveStore, channel: LiveChannelCard, title: String, sub: String, progress: Double?) -> some View {
        let width = Theme.railsLandscapeWidth(wide: wide), height = Theme.railsLandscapeHeight(wide: wide)
        return Button { store.select(channel.id) } label: {
            VStack(alignment: .leading, spacing: SwiftlyTokens.Spacing.sm) {
                Picture(url: nil, width: width, height: height, corner: Theme.cornerTile, progress: progress) {
                    Theme.area.overlay { LiveLogoImage(channel: channel, serverURL: nil, width: width * 0.5, height: height * 0.5) }
                }
                // The caption of the rows around it: the block has one height, so text that grew with the system size ran into itself.
                SwiftlyTileCaption(title: title, subtitle: sub, titleColor: Theme.font, subtitleColor: Theme.fontVeryQuiet,
                                   fixedLines: true, monospacedSubtitle: true,
                                   factor: SwiftlyTileMetrics.typeFactor(Theme.railTileSize(wide: wide)))
                    .frame(width: width, alignment: .leading)
            }
        }
        .buttonStyle(Theme.PressButton())
        .accessibilityElement(children: .combine)
        .accessibilityIdentifier("live-now-tile")
    }
}

/// "Sturm der Liebe · Der größte Wunsch": the series and its episode in one line (just the title when there is no episode title,
/// or when the episode title only repeats it).
func liveProgrammeName(title: String, episode: String?) -> String {
    guard let episode = episode?.trimmingCharacters(in: .whitespacesAndNewlines), !episode.isEmpty,
          episode.caseInsensitiveCompare(title) != .orderedSame else { return title }
    return "\(title) \u{B7} \(episode)"
}

/// A programme in the app's sheet: title, time, genre, text; while it is on air the bar and one button "Einschalten".
/// A later programme has no button (no reminders yet).
struct LiveDetailBody: View {
    let detail: LiveCellDetail
    var progress: Double?
    var tune: () -> Void
    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            // One name everywhere: "Serie · Folgentitel", so the sheet says what the guide's tile and the list row say.
            Text(verbatim: liveProgrammeName(title: detail.title, episode: detail.episodeTitle)).font(Theme.rail).tracking(Theme.lockRail).foregroundStyle(Theme.font)
                .fixedSize(horizontal: false, vertical: true)
            let meta = liveDetailMeta(detail: detail)
            if !meta.isEmpty {
                Text(verbatim: meta).font(Theme.small).monospacedDigit().foregroundStyle(Theme.fontVeryQuiet).padding(.top, SwiftlyTokens.Spacing.xs)
            }
            if let progress { AppParts.bar(min(1, max(0, progress)), round: true).padding(.top, SwiftlyTokens.Spacing.sm) }
            if let text = detail.overview {
                Text(text).font(Theme.body).foregroundStyle(Theme.font).padding(.top, SwiftlyTokens.Spacing.md)
                    .fixedSize(horizontal: false, vertical: true)
            }
            if detail.airing {
                Button(action: tune) { Text("Einschalten").frame(maxWidth: .infinity) }
                    .buttonStyle(.primary())
                    .padding(.top, SwiftlyTokens.Spacing.page)
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(.horizontal, Theme.edgeSpacing)
        .padding(.bottom, SwiftlyTokens.Spacing.sm)
    }
}

/// "Sender bearbeiten": a pushed subpage, one switch per channel ("Zeigen") in the app's settings rows.
struct LiveEditChannels: View {
    let store: LiveStore
    @Environment(\.dismiss) private var back
    var body: some View {
        let channels = store.editList.map { ($0.channel, $0.shown) }
        Subpage(title: String(localized: "Sender bearbeiten"), back: { back() }) {
            ScrollView {
                CardView {
                    ForEach(Array(channels.enumerated()), id: \.element.0.id) { index, entry in
                        if index > 0 { SeparatorLine() }
                        SwiftlyRow(.toggle, symbol: entry.0.favourite ? "heart.fill" : "tv", title: Text(verbatim: entry.0.name),
                                  under: Text(verbatim: entry.0.number),
                                  isOn: Binding(get: { entry.1 }, set: { store.hide(entry.0.id, hidden: !$0) }))
                    }
                }
                .padding(.top, SwiftlyTokens.Spacing.sm)
            }
            .swiftlyNoScrollBars()
            .contentMargins(.bottom, Theme.stripHeight + 12, for: .scrollContent)
        }
        .background(Theme.reason.ignoresSafeArea())
    }
}

/// Programme search: "Sender" and "Sendungen" in Search's block style (the core's titles); no hit is a page state of its own.
struct LiveSearchResults: View {
    let store: LiveStore
    let results: LivePageSearch
    var open: (LiveCellDetail) -> Void
    var body: some View {
        let byId = store.rowsById
        LazyVStack(alignment: .leading, spacing: 0) {
            if !results.channelIds.isEmpty {
                LiveListHeader(text: results.channelsTitle)
                ForEach(results.channelIds, id: \.self) { id in
                    if let row = byId[id] {
                        Button { store.select(id) } label: { LivePortraitRow(row: row, store: store) }
                            .buttonStyle(Theme.PressRow())
                    }
                }
            }
            if results.hasProgrammes {
                LiveListHeader(text: results.programmesTitle)
                ForEach(Array(store.hits.airing.enumerated()), id: \.offset) { _, hit in hitRow(hit, airing: true) }
                ForEach(Array(store.hits.later.enumerated()), id: \.offset) { _, hit in hitRow(hit, airing: false) }
            }
        }
    }
    private func hitRow(_ hit: LiveProgramHit, airing: Bool) -> some View {
        Button {
            if airing { store.select(hit.channelId) } else { open(store.detail(of: hit)) }
        } label: {
            VStack(alignment: .leading, spacing: 0) {
                Text(hit.title).font(Theme.listTitle).foregroundStyle(Theme.font).lineLimit(1)
                Text(verbatim: hit.metaText).font(Theme.small).foregroundStyle(Theme.fontVeryQuiet).lineLimit(1)
            }
            .frame(maxWidth: .infinity, alignment: .leading).padding(.vertical, SwiftlyTokens.Spacing.sm)
            .padding(.horizontal, Theme.margin(wide: false))
            .contentShape(Rectangle())
        }
        .buttonStyle(Theme.PressRow())
    }
}
#else
/// Live TV on the other Apple platforms has its own screens (`TVLive*`, `MacLiveTv`).
struct LiveTVView: View {
    let model: AppModel
    var body: some View { Color.clear }
}
#endif

#if canImport(SwiftlyCore)
extension AppModel {
    /// Asks the core whether this server has Live TV (it answers for Jellyfin and Plex; Emby counts as none).
    func refreshLiveTv() async {
        guard let session,
              let made = try? AppCore.shared.liveChannels(session: session, favourites: [], hidden: [])
        else { liveTvOffered = false; liveTvOn = false; return }
        let offered = (try? await made.live.availability())?.enabled ?? false
        noteLiveTv(offered, of: session)
    }
}
#endif

/// The channel page's identity for the pushed subpage.
struct LiveChannelPageRef: Identifiable, Hashable { let id: String }

#if canImport(SwiftlyCore) && os(iOS)
/// **The channel page ("Programm von <Sender>").** A pushed subpage like a series' season: the app's back arrow and title,
/// logo and number, "Einschalten", the heart, then the programme from the core's guide row. A tap does what the core
/// says (tune the airing one, the sheet for a later one).
struct LiveChannelPage: View {
    let store: LiveStore
    let channelId: String
    var openDetail: (LiveCellDetail) -> Void
    @Environment(\.dismiss) private var back
    @Environment(\.wide) private var wide

    private var index: Int? { store.guideRows.firstIndex { $0.channelId == channelId } }
    private var channel: LiveChannelRow? { store.row(of: channelId) }

    var body: some View {
        Subpage(title: channel?.channel.name ?? "", back: { back() }) {
            ScrollView {
                VStack(alignment: .leading, spacing: 0) {
                    if let channel {
                        HStack(spacing: SwiftlyTokens.Spacing.md) {
                            LiveLogoImage(channel: channel.channel, serverURL: nil, width: 64, height: 40)
                            Text("Sender \(channel.channel.number)").font(Theme.small).monospacedDigit().foregroundStyle(Theme.fontQuiet)
                            Spacer(minLength: 0)
                            Button { store.toggleFavourite(channelId) } label: {
                                Image(icon: channel.channel.favourite ? "heart.fill" : "heart", size: Theme.actionSymbol)
                                    .font(.app(size: Theme.actionSymbol)).foregroundStyle(Theme.font).headerSlot(width: 22)
                            }
                            .buttonStyle(Theme.PressButton())
                            .accessibilityLabel(channel.channel.favourite ? String(localized: "Aus Favoriten") : String(localized: "Zu Favoriten"))
                        }
                        .padding(.horizontal, Theme.margin(wide: wide))
                        Button { store.select(channelId) } label: { Text("Einschalten").frame(maxWidth: .infinity) }
                            .buttonStyle(.primary())
                            .padding(.horizontal, Theme.margin(wide: wide)).padding(.top, SwiftlyTokens.Spacing.lg)
                    }
                    programme.padding(.top, SwiftlyTokens.Spacing.md)
                }
                .padding(.top, SwiftlyTokens.Spacing.sm)
            }
            .swiftlyNoScrollBars()
            .contentMargins(.bottom, Theme.stripHeight + 12, for: .scrollContent)
        }
        .background(Theme.reason.ignoresSafeArea())
    }

    @ViewBuilder private var programme: some View {
        if let index {
            let cells = Array(store.guideRows[index].cells.enumerated()).filter { entry in
                if case .gap = entry.element.kind { return false }
                return true
            }
            if cells.isEmpty {
                Text(verbatim: store.noData.title).font(Theme.body).foregroundStyle(Theme.fontQuiet)
                    .padding(.horizontal, Theme.margin(wide: wide)).padding(.top, SwiftlyTokens.Spacing.sm)
            }
            LazyVStack(alignment: .leading, spacing: 0) {
                ForEach(cells, id: \.offset) { entry in
                    Button {
                        // The channel's row now: the list may have changed since the page was drawn.
                        guard let row = liveGuidePlace(of: channelId, drawnAt: index, in: store.guideRows) else { return }
                        switch store.activate(row: UInt32(row), cell: UInt32(entry.offset)) {
                        case .tune(let id): store.select(id)
                        case .detail(let detail): openDetail(detail)
                        case .nothing: break
                        }
                    } label: {
                        VStack(alignment: .leading, spacing: SwiftlyTokens.Spacing.xs) {
                            Text(entry.element.title).font(Theme.listTitle).foregroundStyle(Theme.font).lineLimit(1)
                            Text(entry.element.label).font(Theme.small).monospacedDigit().foregroundStyle(Theme.fontVeryQuiet).lineLimit(1)
                        }
                        .padding(.vertical, SwiftlyTokens.Spacing.md).padding(.horizontal, Theme.margin(wide: wide))
                        .frame(maxWidth: .infinity, alignment: .leading).contentShape(Rectangle())
                    }
                    .buttonStyle(Theme.PressRow())
                    .overlay(alignment: .top) { if entry.offset != cells.first?.offset { SeparatorLine() } }
                }
            }
        }
    }
}
#endif

#if DEBUG
/// Proof hook: `-SwiftlyLiveScroll <points>` scrolls the Live TV list by that much once it is there (the header's soft edge shows).
private struct LiveGuideScrollHook: ViewModifier {
    func body(content: Content) -> some View {
        content.task {
            let args = ProcessInfo.processInfo.arguments
            guard let at = args.firstIndex(of: "-SwiftlyLiveScroll"), at + 1 < args.count, let y = Double(args[at + 1]) else { return }
            try? await Task.sleep(for: .seconds(5))
            NotificationCenter.default.post(name: Notification.Name("SwiftlyLiveScrollList"), object: y)
        }
    }
}
#endif


/// Tells VoiceOver once when a page enters its error state (the red glow is not heard).
private struct AnnounceOnError: ViewModifier {
    let failed: Bool
    let title: String
    func body(content: Content) -> some View {
        content.onChange(of: failed) { _, now in
            if now { AccessibilityNotification.Announcement(title).post() }
        }
    }
}
