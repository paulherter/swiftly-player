import JellyfinKit
import Observation
import SwiftUI
import SwiftlyCore
import SwiftlyDesign

// Live TV on the Mac: the sidebar row, the guide grid and its states.
// Everything shown comes from the core's `LiveTvVm` (guide, channel list, session); this file draws
// one view per core state and forwards intents. It holds no state flags of its own.

/// Whether the signed-in server offers Live TV (the core's answer) and the model of the screen.
@MainActor
@Observable
final class LiveTvHost {
    /// The core's availability answer; the sidebar row exists only while this is true.
    private(set) var available = false
    private(set) var screen: LiveTvModel?
    @ObservationIgnored private var key = ""

    func refresh(session: Session?, prefs: SwiftlyCore.PlayerPrefs) async {
        let next = session.map { "\($0.serverURL.absoluteString)|\($0.accountKey)" } ?? ""
        guard next != key else { return }
        key = next
        screen?.stopObserving()
        available = false
        screen = nil
        guard let session, let account = AppCore.shared.account(session) else { return }
        guard let tv = try? AppCore.shared.raw.liveTv(
            account: account, locale: AppCore.language, maxStreamingBitrate: 1_000_000_000)
        else { return }
        let answer = try? await tv.availability()
        guard key == next, answer?.enabled == true else { return }
        // The engine the core's player drives: the same driver type the shell gives `PlayerVm` (`CoreAetherPort` over the
        // picture surface); the live session and its tracks menu use this one object.
        let surface = VLCPlayerView()
        let request = EngineRequest(
            itemID: "", source: VLCPlayerView.fileSource(URL(string: "about:blank")!, nil), subtitleFiles: [])
        let port = CoreAetherPort(host: surface, request: request)
        let engine = PlayerEngineDriver(port: port)
        let suffix = session.serverSuffix
        let store = UserDefaults.standard
        let vm = tv.liveTvVm(
            engine: engine, prefs: prefs, sessionId: UUID().uuidString,
            tabs: AppTabInputs(
                liveAvailable: true, liveEnabled: true, wide: true, watchlist: true, downloadsOn: false, hidden: [],
                activeDownloads: 0),
            localFavourites: store.stringArray(forKey: "liveFavoritenLokal" + suffix) ?? [],
            hidden: store.stringArray(forKey: "liveVersteckt" + suffix) ?? [])
        port.feedLiveSession(vm, driver: engine)
        screen = LiveTvModel(live: tv, vm: vm, surface: surface, suffix: suffix)
        screen?.startObserving()
        available = true
    }
}

/// The `@Observable` adapter of `LiveTvVm`: it re-reads what the guide, the list and the session report after each change.
@MainActor
@Observable
final class LiveTvModel {
    private(set) var guideState: LiveGuideState = .idle
    private(set) var listView: LiveListView = .idle
    private(set) var body: LiveGuideBody = .grid
    private(set) var window: LiveGuideWindow?
    private(set) var groups: [LiveChannelGroup] = []
    private(set) var activeGroup = ""
    private(set) var days: [LiveDayChip] = []
    /// Counts up to open the day panel from the scripted run (DEBUG scenario).
    var dayOpenRequest = 0
    private(set) var ruler: [LiveRulerTick] = []
    private(set) var channelRows: [LiveChannelRow] = []
    private(set) var rows: [LiveGuideRow] = []
    private(set) var nowMin: UInt32 = 0
    private(set) var detail: LiveCellDetail?
    /// The core's ready "Danach 21:00 Tatort" line for the open detail (`nil` when nothing follows).
    private(set) var detailAfter: String?
    private(set) var phase: LivePhase = .idle
    private(set) var waitingForPicture = false
    private(set) var busy: LiveBusy?
    private(set) var onNow: [LiveOnNowCard] = []
    private(set) var lastChannel: LiveChannelCard?
    private(set) var hits = LiveSearchHits(channels: [], airing: [], later: [])
    private(set) var searchText = ""
    private(set) var entry = LiveEntryPart(digits: "", candidate: nil)
    /// "Aktualisiert vor …" and the channels hidden on this device, both from the core.
    private(set) var updatedText: String?
    /// The now tag on the ruler (local clock), ready from the core.
    private(set) var nowTag = ""
    private(set) var hidden: [LiveChannelCard] = []
    /// The page's own UI state: search field and the cell the keyboard stands on. The player's channel list popover.
    var searching = false
    var query = ""
    var listOpen = false
    var editing = false
    private(set) var focus: LiveFocus?
    /// The model of the running window (for the in-process proof run only).
    nonisolated(unsafe) static weak var current: LiveTvModel?

    @ObservationIgnored let vm: LiveTvVm
    @ObservationIgnored let surface: VLCPlayerView
    @ObservationIgnored let player: SwiftlyCore.PlayerModel
    @ObservationIgnored private let guide: LiveGuideVm
    @ObservationIgnored private let live: LiveTv
    @ObservationIgnored private let channels: LiveChannelsVm
    @ObservationIgnored private let suffix: String
    @ObservationIgnored private var tasks: [Task<Void, Never>] = []

    init(live: LiveTv, vm: LiveTvVm, surface: VLCPlayerView, suffix: String) {
        self.live = live
        self.vm = vm
        self.surface = surface
        self.suffix = suffix
        self.player = SwiftlyCore.PlayerModel(vm: vm.player())
        self.guide = vm.guide()
        self.channels = vm.channels()
        reload()
        Self.current = self
    }

    /// Keyboard on the grid (LT-06): the core says where an arrow lands; `up`/`down` also tell it which row is looked at.
    func focusInitial() {
        if focus == nil, !rows.isEmpty { focus = guide.initialFocus() }
    }
    func move(_ dir: LiveDir) {
        guard let current = focus else { focusInitial(); return }
        switch guide.neighbour(row: current.row, cell: current.cell, dir: dir) {
        case .cell(let next):
            focus = next
            if dir == .up || dir == .down { guide.send(intent: .focused(row: next.row)) }
        case .paged(let row, let at):
            if let cell = guide.cellAt(row: row, at: at) { focus = LiveFocus(row: row, cell: cell) }
        case .edge: break
        }
    }
    func activateFocus() { if let f = focus { activate(row: f.row, cell: f.cell) } }
    func toNow() { jumpToNow(); focus = nil; focusInitial() }

    /// The Home shelf and the page share this model; it starts following the core once, here, not in a view that may draw nothing.
    func startObserving() {
        stopObserving()
        let guide = guide, channels = channels, vm = vm
        let g = guide.version(), c = channels.version(), s = vm.sessionVersion(), f = vm.version()
        tasks = [
            Task { @MainActor [weak self] in await follow(g, { try await guide.changed(seen: $0) }) { self?.reload() } },
            Task { @MainActor [weak self] in await follow(c, { try await channels.changed(seen: $0) }) { self?.reload() } },
            Task { @MainActor [weak self] in await follow(s, { try await vm.sessionChanged(seen: $0) }) { self?.reload() } },
            Task { @MainActor [weak self] in await follow(f, { try await vm.changed(seen: $0) }) { self?.reload() } },
        ]
        // The shelf on Home reads what airs now: load the list and the first rows even before the page is opened.
        channels.send(intent: .open)
        guide.send(intent: .open)
        guide.send(intent: .scrollTo(firstRow: 0, count: 40))
        // Rows on screen: the channel list fetches now/next ("Danach") only for these.
        channels.send(intent: .window(first: 0, count: 40))
        reload()
    }

    func stopObserving() { tasks.forEach { $0.cancel() }; tasks = [] }

    func open() {
        channels.send(intent: .open)
        guide.send(intent: .open)
        guide.send(intent: .visible(on: true))
        channels.send(intent: .visible(on: true))
        guide.send(intent: .scrollTo(firstRow: 0, count: 40))
        // Rows on screen: the channel list fetches now/next ("Danach") only for these.
        channels.send(intent: .window(first: 0, count: 40))
    }

    func close() {
        guide.send(intent: .visible(on: false))
        channels.send(intent: .visible(on: false))
    }

    func refresh() { guide.send(intent: .refresh); channels.send(intent: .refresh) }
    func pickGroup(_ id: String) {
        channels.send(intent: .group(id: id)); guide.send(intent: .group(id: id))
        guide.send(intent: .scrollTo(firstRow: 0, count: 40))
        // Rows on screen: the channel list fetches now/next ("Danach") only for these.
        channels.send(intent: .window(first: 0, count: 40))
    }
    func pickDay(_ chip: LiveDayChip) { guide.send(intent: .day(dayStartUtcMs: chip.dayStartUtcMs)) }
    func jumpToNow() { guide.send(intent: .jumpToNow) }
    func wantRows(from first: UInt32) {
        guide.send(intent: .scrollTo(firstRow: first, count: 24))
        channels.send(intent: .window(first: first, count: 24))
    }
    func setMinCell(_ minutes: UInt32) { guide.send(intent: .setMinCellMinutes(minutes: minutes)) }
    func search(_ text: String) {
        searchText = text
        channels.send(intent: .search(text: text)); guide.send(intent: .search(text: text))
    }

    /// A click on a cell: the core says what it means (tune a channel airing now, or show the details).
    func activate(row: UInt32, cell: UInt32) {
        switch guide.activate(row: row, cell: cell) {
        case let .tune(channelId): vm.select(channelId: channelId)
        case let .detail(detail):
            self.detail = detail
            let at: Int64? = detail.airing ? nil : rows.indices.contains(Int(row)) && rows[Int(row)].cells.indices.contains(Int(cell)) ? rows[Int(row)].cells[Int(cell)].start : nil
            detailAfter = guide.rowTexts(row: row, at: at)?.afterText
        case .nothing: break
        }
    }

    func show(_ detail: LiveCellDetail) { self.detail = detail; detailAfter = nil }
    func closeDetail() { detail = nil; detailAfter = nil }
    func tune(_ channelId: String) { vm.select(channelId: channelId); detail = nil }
    func toggleFavourite(_ channelId: String) { channels.send(intent: .toggleFavourite(channelId: channelId)) }
    func hide(_ channelId: String) { channels.send(intent: .hide(channelId: channelId, hidden: true)) }
    func setHidden(_ channelId: String, _ hidden: Bool) { channels.send(intent: .hide(channelId: channelId, hidden: hidden)) }
    func retry() { vm.sendSession(intent: .retry) }
    func stop() { vm.sendSession(intent: .stop) }
    func zap(up: Bool) { vm.sendSession(intent: up ? .zapUp : .zapDown) }
    func goPrevious() { channels.send(intent: .previousChannel) }
    func previous() -> LiveChannelCard? { channels.previousChannel() }
    func endOtherSession(_ id: String) { vm.endSession(sessionId: id) }
    func listFailureText(_ failure: LiveFailure) -> String { live.failureText(failure: failure) }
    func failureText(_ failure: LiveTuneFailure) -> LiveTuneFailureText { vm.tuneFailureText(failure: failure) }
    func menuChannels() -> [LiveChannelCard] { channels.miniList(group: activeGroup) }
    func row(of channelId: String) -> LiveChannelRow? { channelRows.first { $0.channel.id == channelId } }
    func digit(_ d: UInt8) { channels.send(intent: .digit(digit: d, atMs: Int64(Date().timeIntervalSince1970 * 1000))) }
    func separator() { channels.send(intent: .separator(atMs: Int64(Date().timeIntervalSince1970 * 1000))) }

    var tunedId: String? {
        switch phase {
        case .selecting(let id), .opening(let id), .playing(let id, _), .retuning(let id, _), .failed(let id, _): id
        default: nil
        }
    }
    var isOpen: Bool { if case .idle = phase { false } else if case .closing = phase { false } else { true } }

    func neighbour(row: UInt32, cell: UInt32, dir: LiveDir) -> LiveNeighbour { guide.neighbour(row: row, cell: cell, dir: dir) }
    func cellDetail(row: UInt32, cell: UInt32) -> LiveCellDetail? { guide.cellDetail(row: row, cell: cell) }

    private func reload() {
        let defaults = UserDefaults.standard
        for effect in channels.takeEffects() {
            switch effect {
            case .saveLocalFavourites(let ids): defaults.set(ids, forKey: "liveFavoritenLokal" + suffix)
            case .saveHidden(let ids): defaults.set(ids, forKey: "liveVersteckt" + suffix)
            case .tune(let id): vm.select(channelId: id)
            default: break
            }
        }
        guideState = guide.state().state
        body = guide.body()
        window = guide.window().window
        days = guide.days()
        ruler = guide.ruler()
        nowMin = guide.nowLineMin()
        listView = channels.view()
        groups = channels.groups()
        activeGroup = channels.activeGroup()
        let count = guide.window().channels
        rows = count == 0 ? [] : guide.rows(start: 0, count: count)
        channelRows = count == 0 ? [] : channels.rows(start: 0, count: count)
        let session = vm.session()
        phase = session.phase
        waitingForPicture = session.waitingForPicture
        busy = vm.state().busy
        onNow = channels.onNow()
        lastChannel = channels.lastChannel()
        hits = channels.search()
        entry = channels.entry()
        updatedText = channels.updatedText()
        nowTag = guide.nowLabel()
        hidden = channels.hiddenChannels()
    }
}

@MainActor
private func follow(
    _ start: UInt64, _ changed: @escaping @Sendable (UInt64) async throws -> Change, _ apply: @MainActor () -> Void
) async {
    var seen = start
    while !Task.isCancelled {
        guard let change = try? await changed(seen) else { return }
        seen = change.version
        apply()
    }
}

// MARK: - Screen

/// The Live TV page: title, group chips and the guide grid; the states replace the grid.
struct MacLiveTvView: View {
    let host: LiveTvHost

    var body: some View {
        if let model = host.screen {
            MacLiveGuide(model: model)
        } else {
            Color.clear
        }
    }
}

struct MacLiveGuide: View {
    let model: LiveTvModel
    @FocusState private var fieldFocus: Bool
    private var editing: Bool { get { model.editing } nonmutating set { model.editing = newValue } }
    private var searching: Bool { get { model.searching } nonmutating set { model.searching = newValue } }
    private var query: String { get { model.query } nonmutating set { model.query = newValue } }

    private var perMinute: CGFloat { CGFloat(SwiftlyDesignTokens.Desktop.sizeGuidePointsPerMinute) }
    private var rowHeight: CGFloat { CGFloat(SwiftlyDesignTokens.Desktop.sizeGuideRow) }
    private var rulerHeight: CGFloat { CGFloat(SwiftlyDesignTokens.Desktop.sizeGuideRuler) }

    var body: some View {
        GeometryReader { proxy in
            let narrow = proxy.size.width < 700
            let column = CGFloat(narrow ? SwiftlyDesignTokens.Desktop.sizeGuideChannelColumnNarrow
                                        : SwiftlyDesignTokens.Desktop.sizeGuideChannelColumn)
            VStack(alignment: .leading, spacing: 0) {
                header.zIndex(1)
                banner
                if searching && !query.isEmpty {
                    MacLiveSearchResults(model: model, query: query)
                } else {
                    content(column: column, narrow: narrow)
                }
            }
        }
        .background(Theme.groupsArea)
        .task { model.open() }
        .onDisappear { model.close() }
        .focusable()
        .focusEffectDisabled()
        .onKeyPress(.upArrow) { searching ? .ignored : (model.move(.up), .handled).1 }
        .onKeyPress(.downArrow) { searching ? .ignored : (model.move(.down), .handled).1 }
        .onKeyPress(.leftArrow) { searching ? .ignored : (model.move(.left), .handled).1 }
        .onKeyPress(.rightArrow) { searching ? .ignored : (model.move(.right), .handled).1 }
        .onKeyPress(.return) { searching ? .ignored : (model.activateFocus(), .handled).1 }
        .onKeyPress(.escape) { searching ? .ignored : (model.toNow(), .handled).1 }
        .swiftlySheet(opened: Binding(get: { model.detail != nil }, set: { if !$0 { model.closeDetail() } })) {
            if let shown = model.detail {
                MacLiveDetail(detail: shown, after: model.detailAfter, tune: { model.tune(shown.channelId) }, close: { model.closeDetail() })
            }
        }
        .swiftlySheet(opened: Binding(get: { model.editing }, set: { model.editing = $0 })) { MacLiveEditChannels(model: model) { editing = false } }
        .accessibilityIdentifier("live-tv")
    }

    private var header: some View {
        HStack(spacing: SwiftlyTokens.Spacing.sm) {
            VStack(alignment: .leading, spacing: 0) {
                Text("Live TV").font(.swiftly(SwiftlyTokens.TypeScale.titleLarge)).foregroundStyle(Theme.font)
                if let updated = model.updatedText, !searching {
                    Text(verbatim: updated).font(.swiftly(SwiftlyTokens.TypeScale.captionSmall)).foregroundStyle(Theme.fontQuiet)
                        .accessibilityIdentifier("live-updated")
                }
            }
            if searching {
                // The family's search field (same part as the iPad's header search); Escape and the clear button end the search.
                SwiftlySearchField(.filled, text: Binding(get: { model.query }, set: { model.query = $0 }),
                                   placeholder: Text("Sender oder Sendung"), clearLabel: Text("Suche löschen"),
                                   icon: Image(icon: "magnifyingglass", size: 14),
                                   clearIcon: Image(icon: "xmark.circle.fill", size: 16), focused: $fieldFocus)
                    .environment(\.swiftlyTypeface, .app)
                    .onChange(of: query) { _, text in model.search(text) }
                    .onExitCommand { endSearch() }
                    .frame(minWidth: 160, idealWidth: 300, maxWidth: 300)
            } else {
                Button { searching = true; fieldFocus = true } label: {
                    Image(icon: "magnifyingglass", size: 16).foregroundStyle(Theme.fontQuiet).frame(width: 30, height: 30)
                }
                .buttonStyle(.plain).keyboardShortcut("f", modifiers: .command)
                .accessibilityLabel(String(localized: "Suche")).help(String(localized: "Suche"))
            }
            Spacer(minLength: 16)
            if !searching {
                Button { editing = true } label: {
                    Image(icon: "slider.horizontal.3", size: 16).foregroundStyle(Theme.fontQuiet).frame(width: 30, height: 30)
                }
                .buttonStyle(.plain).accessibilityLabel(String(localized: "Sender bearbeiten")).help(String(localized: "Sender bearbeiten"))
                .accessibilityIdentifier("live-edit")
                ScrollView(.horizontal, showsIndicators: false) {
                    HStack(spacing: SwiftlyTokens.Spacing.sm) {
                        ForEach(model.groups, id: \.id) { group in
                            AppParts.chip(group.title, symbol: group.id == "favourites" ? "star" : nil, selected: group.id == model.activeGroup) { model.pickGroup(group.id) }
                        }
                    }
                }
                .scrollClipDisabled()
                .fixedSize(horizontal: false, vertical: true)
                // The day picker (core `days`): a popup pill with the day on screen, the other days in its menu.
                if let today = model.days.first(where: \.isToday) ?? model.days.first {
                    let shown = model.days.last { $0.dayStartUtcMs <= (model.window?.origin ?? 0) } ?? today
                    SelectionButton(symbol: "calendar", value: shown.title, entries: model.days,
                                    label: { $0.title }, isSelected: { $0.dayStartUtcMs == shown.dayStartUtcMs },
                                    select: { model.pickDay($0) }, panelWidth: 160, openRequest: model.dayOpenRequest, panelTrailing: true)
                        .accessibilityIdentifier("live-day")
                }
            }
        }
        .padding(.horizontal, CGFloat(SwiftlyDesignTokens.Desktop.spacePage))
        .padding(.top, Theme.sidebarTop)
        .padding(.bottom, SwiftlyTokens.Spacing.md)
    }

    private func endSearch() { query = ""; model.search(""); searching = false }

    /// The state banners of the core's guide state: updating, stale (with the way out), offline, back online.
    @ViewBuilder
    private var banner: some View {
        let text: String? = {
            switch model.guideState {
            case .cached(let refreshing, _) where refreshing: String(localized: "Wird aktualisiert")
            case .offline: String(localized: "Kein Netz")
            default: nil
            }
        }()
        HStack(spacing: SwiftlyTokens.Spacing.sm) {
            if case .stale = model.guideState {
                // The age comes as ready text from the core ("Aktualisiert vor 2 Min."), the one wording on every platform.
                Text(verbatim: model.updatedText ?? "").foregroundStyle(Theme.fontQuiet)
                Button(String(localized: "Aktualisieren")) { model.refresh() }
            } else if case .backOnline = model.listView {
                Text("Wieder online").foregroundStyle(Theme.fontQuiet)
            } else if let text {
                Text(text).foregroundStyle(Theme.fontQuiet)
            }
        }
        .font(.swiftly(SwiftlyTokens.TypeScale.captionDefault))
        .padding(.horizontal, CGFloat(SwiftlyDesignTokens.Desktop.spacePage))
    }

    @ViewBuilder
    private func content(column: CGFloat, narrow: Bool) -> some View {
        switch model.listView {
        case .idle, .loading:
            SwiftlyStatusPage(.loading, title: "Live TV wird geladen")
        case .failed(let failure):
            SwiftlyStatusPage(.error, symbol: "exclamationmark.triangle", title: LocalizedStringKey(model.listFailureText(failure)),
                              primary: (title: "Nochmal versuchen", perform: model.refresh))
        case .noChannels:
            SwiftlyStatusPage(.empty, symbol: "tv", title: "Dieser Server hat kein Live TV.")
        case .allHidden:
            SwiftlyStatusPage(.empty, symbol: "eye.slash", title: "Alle Sender sind ausgeblendet.",
                              primary: (title: "Sender bearbeiten", perform: { editing = true }))
        case .emptyGroup:
            if case let .emptyGroup(_, text) = model.body {
                SwiftlyStatusPage(.empty, symbol: "tv", title: LocalizedStringKey(text),
                                  primary: (title: "Alle Sender zeigen", perform: { model.pickGroup("all") }))
            } else { SwiftlyStatusPage(.empty, symbol: "tv", title: "Keine Sender") }
        case .rows, .stale, .offline, .backOnline:
            grid(column: column, narrow: narrow)
        }
    }

    private func grid(column: CGFloat, narrow: Bool) -> some View {
        let minutes = CGFloat(model.ruler.last?.minute ?? 0) + 60
        return ScrollViewReader { reader in
        ScrollView([.horizontal, .vertical]) {
            ZStack(alignment: .topLeading) {
                LazyVStack(alignment: .leading, spacing: 0, pinnedViews: []) {
                    Color.clear.frame(height: rulerHeight)
                    ForEach(Array(model.rows.enumerated()), id: \.offset) { index, row in
                        HStack(spacing: 0) {
                            Color.clear.frame(width: column, height: rowHeight)
                            // Lazy: only the cells near the window exist. With every cell of the day present, each scroll step
                            // walked all their views (a fifth of the frames came late on the trackpad).
                            LazyHStack(alignment: .top, spacing: 0) {
                                ForEach(Array(row.cells.enumerated()), id: \.offset) { cellIndex, cell in
                                    let before = cellIndex > 0 ? row.cells[cellIndex - 1].endMin : 0
                                    if cell.startMin > before {
                                        Color.clear.frame(width: CGFloat(cell.startMin - before) * perMinute, height: rowHeight)
                                    }
                                    cellView(cell, row: UInt32(index), index: UInt32(cellIndex))
                                }
                            }
                            .frame(width: minutes * perMinute, height: rowHeight, alignment: .leading)
                        }
                        .onAppear { if !row.loaded { model.wantRows(from: UInt32(index)) } }
                    }
                }
                // Ruler: the core's ticks, and the now pill on the now line (design: m-guide).
                ForEach(model.ruler, id: \.minute) { tick in
                    Text(verbatim: tick.label).font(.swiftly(SwiftlyTokens.TypeScale.captionSmall)).monospacedDigit().foregroundStyle(Theme.fontQuiet)
                        .offset(x: column + CGFloat(tick.minute) * perMinute + 4, y: 6)
                        .accessibilityHidden(true)
                }
                Text(verbatim: model.nowTag).font(.swiftly(SwiftlyTokens.TypeScale.captionStrong)).monospacedDigit().foregroundStyle(Color.black)
                    .padding(.horizontal, SwiftlyTokens.Spacing.sm).frame(height: 20)
                    .background(Theme.accent, in: Capsule())
                    .offset(x: column + CGFloat(model.nowMin) * perMinute - 24, y: 4)
                    .accessibilityHidden(true)
                // Now line.
                Rectangle().fill(Theme.font)
                    .frame(width: CGFloat(SwiftlyDesignTokens.Desktop.sizeNowLine))
                    .offset(x: column + CGFloat(model.nowMin) * perMinute)
                    .accessibilityHidden(true)
                channelColumn(width: column, narrow: narrow)
            }
        }
        .scrollIndicators(.automatic)
        .onChange(of: model.focus) { _, now in
            if let now { reader.scrollTo("cell-\(now.row)-\(now.cell)") }
        }
        .task { model.focusInitial() }
        }
    }

    private func channelColumn(width: CGFloat, narrow: Bool) -> some View {
        LazyVStack(spacing: 0) {
            Color.clear.frame(height: rulerHeight)
            ForEach(model.channelRows, id: \.channel.id) { row in
              Button { model.tune(row.channel.id) } label: {
                HStack(spacing: SwiftlyTokens.Spacing.sm) {
                    Text(row.channel.number).font(.swiftly(SwiftlyTokens.TypeScale.labelTile)).foregroundStyle(Theme.fontQuiet)
                        .frame(minWidth: 28, alignment: .trailing)
                    MacLiveLogo(channel: row.channel, width: narrow ? 24 : 44, height: 32)
                    if !narrow {
                        Text(row.channel.name).font(Theme.tile).foregroundStyle(Theme.font).lineLimit(1)
                    }
                    Spacer(minLength: 0)
                }
                .padding(.horizontal, SwiftlyTokens.Spacing.md)
                .frame(width: width, height: rowHeight)
                .modifier(MacLiveRowHover(base: Theme.groupsArea))
                .contentShape(Rectangle())
              }
              .buttonStyle(.plain)
                .accessibilityLabel(row.label)
                .help(row.label)
                .swiftlyContextMenu {
                    Button("Einschalten") { model.tune(row.channel.id) }
                    Button(row.channel.favourite ? "Aus Favoriten" : "Zu Favoriten") { model.toggleFavourite(row.channel.id) }
                    Button("Infos zur Sendung") { if let d = infoDetail(row) { model.show(d) } }
                    Button("Programm von \(row.channel.name)") { query = row.channel.name; searching = true; model.search(row.channel.name) }
                    Button("Sender ausblenden") { model.hide(row.channel.id) }
                }
            }
        }
    }

    private func infoDetail(_ row: LiveChannelRow) -> LiveCellDetail? {
        guard let r = model.rows.firstIndex(where: { $0.channelId == row.channel.id }),
              let c = model.rows[r].cells.firstIndex(where: { $0.airing }) else { return nil }
        return model.cellDetail(row: UInt32(r), cell: UInt32(c))
    }

    private func cellMeta(_ cell: LiveGuideCell, row: Int) -> String? {
        switch cell.kind {
        case .gap: return String(localized: "Keine Daten")
        case .block: return cell.startText
        case .program:
            // The time left only from a row that shows this very programme (`LiveGuideCell.remainingText(from:)`).
            let channel = model.rows.indices.contains(row) ? model.row(of: model.rows[row].channelId) : nil
            return cell.remainingText(from: channel) ?? cell.startText
        }
    }

    private func cellView(_ cell: LiveGuideCell, row: UInt32, index: UInt32) -> some View {
        let width = max(CGFloat(cell.endMin - cell.startMin) * perMinute - 2, 0)
        let focused = model.focus == LiveFocus(row: row, cell: index)
        return Button { model.activate(row: row, cell: index) } label: {
            VStack(alignment: .leading, spacing: SwiftlyTokens.Spacing.xs) {
                Text(cell.title).font(Theme.tile).lineLimit(1)
                    .foregroundStyle(cell.airing ? Theme.font : Theme.fontQuiet)
                // Second line (design .cell .m): "Noch X Min." from the core for the running program, the start time for later ones.
                if let meta = cellMeta(cell, row: Int(row)), width > 70 {
                    Text(verbatim: meta).font(.swiftly(SwiftlyTokens.TypeScale.captionSmall)).monospacedDigit().lineLimit(1)
                        .foregroundStyle(Theme.fontQuiet)
                }
            }
            .padding(.horizontal, SwiftlyTokens.Spacing.md)
            .frame(width: width, height: rowHeight - 2, alignment: .leading)
            .modifier(MacLiveRowHover(base: cell.airing ? Theme.raised : Theme.area, corner: Theme.cornerButton))
        }
        .buttonStyle(Theme.PressButton())
        .overlay {
            RoundedRectangle(cornerRadius: Theme.cornerButton).strokeBorder(Theme.accent, lineWidth: 2)
                .opacity(focused ? 1 : 0)
                .animation(Theme.timeFloat, value: focused)
        }
        .id("cell-\(row)-\(index)")
        // The two points the cell is narrower than its slot: the gap to the next one.
        .padding(.trailing, min(2, CGFloat(cell.endMin - cell.startMin) * perMinute))
        .accessibilityLabel(cell.label)
        .help(cell.label)
    }
}

/// "Sender bearbeiten": a star (favourite) and a switch (visible) per channel, hidden ones at the end. Core: favourite and hide intents.
struct MacLiveEditChannels: View {
    let model: LiveTvModel
    let close: () -> Void
    var body: some View {
        VStack(spacing: 0) {
            HStack {
                Text("Sender bearbeiten").font(.swiftly(SwiftlyTokens.TypeScale.headingSection)).foregroundStyle(Theme.font)
                Spacer()
                Button(String(localized: "Fertig"), action: close).keyboardShortcut(.defaultAction)
            }
            .padding(SwiftlyTokens.Spacing.page)
            ScrollView {
                LazyVStack(spacing: 0) {
                    ForEach(model.channelRows, id: \.channel.id) { line($0.channel, visible: true) }
                    ForEach(model.hidden, id: \.id) { line($0, visible: false) }
                }
                .padding(.horizontal, SwiftlyTokens.Spacing.page)
            }
        }
        .frame(maxWidth: .infinity).frame(height: 520)
        .background(Theme.groupsArea)
        .accessibilityIdentifier("live-edit-sheet")
    }
    private func line(_ channel: LiveChannelCard, visible: Bool) -> some View {
        HStack(spacing: SwiftlyTokens.Spacing.md) {
            Button { model.toggleFavourite(channel.id) } label: {
                Image(icon: channel.favourite ? "star.fill" : "star", size: 16).frame(width: 28, height: 28)
            }
            .buttonStyle(.plain)
            .accessibilityLabel(channel.favourite ? String(localized: "Aus Favoriten") : String(localized: "Zu Favoriten"))
            Text(channel.number).foregroundStyle(Theme.fontQuiet).monospacedDigit().frame(minWidth: 32, alignment: .trailing)
            Text(channel.name).lineLimit(1)
            Spacer()
            Toggle(String(localized: "Sichtbar"), isOn: Binding(get: { visible }, set: { model.setHidden(channel.id, !$0) }))
                .labelsHidden().toggleStyle(.switch).controlSize(.small)
        }
        .foregroundStyle(Theme.font)
        .frame(height: 40)
    }
}

/// Hover state for list rows: the shared hover surface, same pattern as the other Mac lists.
private struct MacLiveRowHover: ViewModifier {
    let base: Color
    var corner: CGFloat = 0
    @State private var hovers = false
    func body(content: Content) -> some View {
        content
            .background(hovers ? Theme.hoverArea : base, in: RoundedRectangle(cornerRadius: corner))
            .onHover { hovers = $0 }
            .animation(Theme.timeFloat, value: hovers)
    }
}

extension LiveCellDetail: @retroactive Identifiable {
    public var id: String { channelId + title + timeText }
}

/// A programme: title, time, genre, text, the main button "Einschalten" (no LIVE badge, no badge wall). A sheet in the middle.
struct MacLiveDetail: View {
    let detail: LiveCellDetail
    var after: String?
    var tune: () -> Void
    var close: () -> Void
    var body: some View {
        VStack(alignment: .leading, spacing: SwiftlyTokens.Spacing.md) {
            Text(detail.title).font(.swiftly(SwiftlyTokens.TypeScale.headingSection)).foregroundStyle(Theme.font)
            if let episode = detail.episodeTitle { Text(episode).foregroundStyle(Theme.fontQuiet) }
            Text([detail.timeText, detail.genre].compactMap { $0 }.joined(separator: " \u{00B7} "))
                .font(.swiftly(SwiftlyTokens.TypeScale.bodySmall)).foregroundStyle(Theme.fontQuiet)
            if !detail.timeRange.isEmpty {
                Text([detail.timeRange, detail.remainingInline].compactMap { $0 }.joined(separator: " \u{00B7} "))
                    .font(.swiftly(SwiftlyTokens.TypeScale.bodySmall)).monospacedDigit().foregroundStyle(Theme.fontQuiet)
            }
            if let after { Text(verbatim: after).font(.swiftly(SwiftlyTokens.TypeScale.bodySmall)).monospacedDigit().foregroundStyle(Theme.fontQuiet) }
            if let text = detail.overview {
                ScrollView { Text(text).font(.swiftly(SwiftlyTokens.TypeScale.bodyDefault)).foregroundStyle(Theme.font)
                    .frame(maxWidth: .infinity, alignment: .leading).fixedSize(horizontal: false, vertical: true) }
            }
            Spacer(minLength: 0)
            HStack {
                Button("Schließen", action: close).buttonStyle(.secondary()).keyboardShortcut(.cancelAction)
                Button(action: tune) { Text("Einschalten") }.buttonStyle(.primary()).keyboardShortcut(.defaultAction)
            }
        }
        .padding(SwiftlyTokens.Spacing.xl).frame(maxWidth: .infinity, alignment: .topLeading).frame(minHeight: 300, idealHeight: 300, maxHeight: 560)
        .background(Theme.reason)
    }
}

struct MacLiveLogo: View {
    let channel: LiveChannelCard
    var width: CGFloat = 56
    var height: CGFloat = 40
    var body: some View {
        ZStack {
            // lint-components: allow per-channel placeholder hue from data
            Color(hue: Double(channel.hue) / 360, saturation: 0.35, brightness: 0.35)
            if let logo = channel.logo, let url = URL(string: logo.url) {
                NetworkImage(url: url, art: .fit)
            } else {
                Text(channel.initials).font(.swiftly(SwiftlyTokens.TypeScale.labelGroup)).foregroundStyle(Theme.font)
            }
        }
        .frame(width: width, height: height)
        .clipShape(RoundedRectangle(cornerRadius: Theme.corner))
    }
}

/// Search hits: channels and programmes (airing now, later), all texts from the core's hits.
struct MacLiveSearchResults: View {
    let model: LiveTvModel
    let query: String
    var body: some View {
        let channels = model.channelRows.enumerated().filter { model.hits.channels.contains(UInt32($0.offset)) }.map(\.element)
        if channels.isEmpty && model.hits.airing.isEmpty && model.hits.later.isEmpty {
            VStack(spacing: SwiftlyTokens.Spacing.md) {
                Text(String(localized: "Nichts gefunden f\u{00FC}r \u{201E}\(query)\u{201C}.")).foregroundStyle(Theme.fontQuiet)
                AppParts.chip(String(localized: "Suche l\u{00F6}schen")) { model.search("") }
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity)
        } else {
            ScrollView {
                LazyVStack(alignment: .leading, spacing: SwiftlyTokens.Spacing.sm) {
                    if !channels.isEmpty {
                        title("Sender")
                        ForEach(channels, id: \.channel.id) { row in
                            Button { model.tune(row.channel.id) } label: {
                                HStack(spacing: SwiftlyTokens.Spacing.md) {
                                    MacLiveLogo(channel: row.channel)
                                    VStack(alignment: .leading, spacing: 0) {
                                        Text("\(row.channel.number) \(row.channel.name)").foregroundStyle(Theme.font).lineLimit(1)
                                        Text([row.now?.title, row.remainingText].compactMap { $0 }.joined(separator: " \u{00B7} "))
                                            .font(.swiftly(SwiftlyTokens.TypeScale.captionDefault)).foregroundStyle(Theme.fontQuiet).lineLimit(1)
                                    }
                                    Spacer(minLength: 0)
                                }
                                .modifier(MacLiveRowHover(base: .clear))
                                .contentShape(Rectangle())
                            }
                            .buttonStyle(.plain)
                        }
                    }
                    if !model.hits.airing.isEmpty || !model.hits.later.isEmpty {
                        title("Sendungen")
                        ForEach(Array(model.hits.airing.enumerated()), id: \.offset) { _, hit in hitRow(hit, airing: true) }
                        ForEach(Array(model.hits.later.enumerated()), id: \.offset) { _, hit in hitRow(hit, airing: false) }
                    }
                }
                .padding(.horizontal, CGFloat(SwiftlyDesignTokens.Desktop.spacePage))
            }
        }
    }
    private func title(_ key: LocalizedStringKey) -> some View {
        Text(key).font(.swiftly(SwiftlyTokens.TypeScale.labelGroup)).foregroundStyle(Theme.fontQuiet).padding(.top, SwiftlyTokens.Spacing.sm)
    }
    private func hitRow(_ hit: LiveProgramHit, airing: Bool) -> some View {
        let name = model.row(of: hit.channelId)?.channel.name ?? ""
        return Button {
            if airing { model.tune(hit.channelId) } else {
                model.show(LiveCellDetail(channelId: hit.channelId, title: hit.title, episodeTitle: hit.episodeTitle,
                                          timeText: name, timeRange: "", remainingInline: nil, genre: nil, overview: nil, airing: false,
                                          metaText: "", tuneLabel: ""))
            }
        } label: {
            VStack(alignment: .leading, spacing: 0) {
                Text(hit.title).foregroundStyle(Theme.font).lineLimit(1)
                Text(verbatim: hit.metaText)
                    .font(.swiftly(SwiftlyTokens.TypeScale.captionDefault)).foregroundStyle(Theme.fontQuiet).lineLimit(1)
            }
            .frame(maxWidth: .infinity, alignment: .leading).padding(.vertical, SwiftlyTokens.Spacing.sm)
            .modifier(MacLiveRowHover(base: .clear))
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
    }
}

extension LiveDayChip: Identifiable { public var id: Int64 { dayStartUtcMs } }
