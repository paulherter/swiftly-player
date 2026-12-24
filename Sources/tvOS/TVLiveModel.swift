import Foundation
import Observation
import SwiftUI
import SwiftlyCore

/// **Live TV on Apple TV: the screen's one model over the core's `LiveTvVm` facade.**
///
/// Nothing is decided here. The core owns the channel list, the guide, the live session and the player; this class
/// only mirrors their parts into observable values (re-read on each `changed`) and forwards intents. The player view
/// (`VLCPlayerView`) exists before the facade because the facade needs its engine at construction.
@MainActor
@Observable
final class TVLiveModel: ChannelListHost {
    let vm: LiveTvVm
    let player: PlayerModel
    /// The picture surface the core's engine draws into (shown by `TVLivePlayerView`).
    let surface: VLCPlayerView
    /// The way to that engine (the surface has none of its own in Live TV): the subtitles' lift goes through it.
    let port: CoreAetherPort

    // Mirrored parts. All reads go through the core; `refresh()` re-reads them when a version moved.
    private(set) var guideState: LiveGuideState = .idle
    /// The channel list's page state, read only while "Sender bearbeiten" is open.
    private(set) var page: LivePageState = .loading
    @ObservationIgnored private var editing = false
    /// "Sender bearbeiten" started the observe loops itself (else Home's rail did, and they go on after it).
    @ObservationIgnored private var observesForEdit = false
    private(set) var body: LiveGuideBody = .grid
    private(set) var window: LiveGuideWindowPart?
    private(set) var ruler: [LiveRulerTick] = []
    /// The now tag's text on the ruler (the local clock, from the core).
    private(set) var nowLabel = ""
    private(set) var days: [LiveDayChip] = []
    /// The day box texts, from the core ("Tag", "Dein Server hat Programm für 7 Tage.").
    private(set) var daySheetTitle = ""
    private(set) var daySheetFootnote = ""
    private(set) var groups: [LiveChannelGroup] = []
    private(set) var activeGroup = ""
    private(set) var listView: LiveListView = .idle
    private(set) var channelRows: [LiveChannelRow] = []
    @ObservationIgnored private var channelPositions: [String: UInt32] = [:]
    /// The channel rows by id, written together with `channelRows`: a guide row finds its channel by id, never by its place.
    private(set) var rowsById: [String: LiveChannelRow] = [:]
    /// The row of the channel that plays, whatever group is chosen (F-444).
    private(set) var playingRow: LiveChannelRow?
    private(set) var guideRows: [LiveGuideRow] = []
    /// The channels of `guideRows` in order: moves only when rows come, go or change places, not when their programmes arrive.
    private(set) var guideOrder: [String] = []
    private(set) var tabs: LiveTabs
    private(set) var busy: LiveBusy?
    private(set) var phase: LivePhase = .idle
    private(set) var waitingForPicture = false
    @ObservationIgnored private let live: LiveTv
    private(set) var notices: [LiveNotice] = []
    private(set) var onNow: [LiveOnNowCard] = []
    private(set) var lastChannel: LiveChannelCard?
    private(set) var entry = LiveEntryPart(digits: "", candidate: nil)
    private(set) var hits = LiveSearchHits(channels: [], airing: [], later: [])
    /// The channels the search finds in the whole list, whatever group chip is chosen (SP-178).
    private(set) var searchRows: [LiveChannelRow] = []
    private(set) var hidden: [LiveChannelCard] = []
    private(set) var favouritesOnServer = true
    /// The text in the search field (the core filters the list and the grid by it).
    private(set) var searchText = ""
    /// The one-time player hint (6 s) was shown once on this device.
    private(set) var hintSeen = UserDefaults.standard.bool(forKey: TVLiveModel.hintKey)

    static let hintKey = "liveHinweisGesehen"
    @ObservationIgnored private let channelsVm: LiveChannelsVm
    @ObservationIgnored private let suffix: String
    @ObservationIgnored private let account: String?
    @ObservationIgnored private weak var app: AppModel?
    /// The stored list of hidden channels is that of the profile in front: only its own model may write there (F-405).
    private var ownerInFront: Bool { app?.session?.accountKey == account }
    @ObservationIgnored private var hiddenList: LiveHiddenList
    /// The one of the signed-in account (`MainView` holds it).
    @ObservationIgnored private static weak var current: TVLiveModel?

    /// The hidden channels of this account changed on another device; stored already (`AppModel.applySynced`).
    static func hiddenArrived(_ ids: [String], account: String) {
        guard let current, current.account == account else { return }
        current.hiddenList.arrived(ids)
        current.takeHidden()
    }
    @ObservationIgnored private let guideVm: LiveGuideVm
    @ObservationIgnored private var guideRead = LiveGuideRead()
    @ObservationIgnored private var tasks: [Task<Void, Never>] = []

    /// How many rows the screen asks the core for at once (the grid is lazy: a window around the focus).
    static let rowWindow: UInt32 = 12
    /// Rows the channel list may fetch now/next for (the whole line-up of a typical server).
    static let windowRows: UInt32 = 40

    /// `nil` without a session the core can serve.
    static func make(app: AppModel) -> TVLiveModel? {
        guard let account = AppCore.shared.account(app.session) else { return nil }
        let surface = VLCPlayerView()
        let request = EngineRequest(
            itemID: "", source: VLCPlayerView.fileSource(URL(string: "about:blank")!, nil), subtitleFiles: [])
        let port = CoreAetherPort(host: surface, request: request)
        let engine = PlayerEngineDriver(port: port)
        let hidden = saved("liveVersteckt", app)
        do {
            let live = try AppCore.shared.raw.liveTv(
                account: account, locale: AppCore.language, maxStreamingBitrate: 1_000_000_000)
            let prefs = CorePlaybackBackend.prefs(app)
            let vm = live.liveTvVm(
                engine: engine, prefs: prefs, sessionId: UUID().uuidString,
                tabs: AppTabInputs(
                    liveAvailable: false, liveEnabled: UserDefaults.standard.object(forKey: "liveAktiv") as? Bool ?? true, wide: true, watchlist: true, downloadsOn: false,
                    hidden: [], activeDownloads: 0),
                localFavourites: saved("liveFavoritenLokal", app), hidden: hidden)
            port.feedLiveSession(vm, driver: engine)
            let made = TVLiveModel(live: live, vm: vm, surface: surface, port: port, app: app, hidden: hidden)
            current = made
            return made
        } catch { return nil }
    }

    /// The settings the core asks the shell to keep (`liveFavoritenLokal`, `liveVersteckt`): per server, as a list.
    private static func saved(_ name: String, _ app: AppModel) -> [String] {
        UserDefaults.standard.stringArray(forKey: name + (app.session?.serverSuffix ?? "")) ?? []
    }

    private init(live: LiveTv, vm: LiveTvVm, surface: VLCPlayerView, port: CoreAetherPort, app: AppModel, hidden: [String]) {
        self.suffix = app.session?.serverSuffix ?? ""
        self.account = app.session?.accountKey
        self.app = app
        self.hiddenList = LiveHiddenList(hidden)
        self.live = live
        self.vm = vm
        self.surface = surface
        self.port = port
        self.player = PlayerModel(vm: vm.player())
        self.channelsVm = vm.channels()
        self.guideVm = vm.guide()
        self.tabs = vm.state().tabs
        let asked = app.session
        Task { [weak self, weak app] in
            // The server decides whether the tab exists; the tab rule itself lives in `AppTabsVm`.
            let on = (try? await live.availability())?.enabled ?? false
            // The settings' "Funktionen" switch shows when the server offers Live TV, also while the switch is off.
            if let asked { app?.noteLiveTv(on, of: asked) }
            self?.vm.sendTabs(intent: .liveAvailability(on: on))
            self?.refresh()
        }
    }

    /// The settings switch `liveAktiv` changed: the core's tab rule decides whether the tab stays (server offer and switch).
    func setSwitch(_ on: Bool) { vm.sendTabs(intent: .liveEnabled(on: on)); refresh() }

    /// Starts the observe loops, one per core part (cancelled by `stopObserving`).
    func startObserving() {
        stopObserving()
        let vm = vm, guide = guideVm, channels = channelsVm, player = player
        let seenSession = vm.sessionVersion(), seenGuide = guide.version(), seenChannels = channels.version()
        let seenFacade = vm.version()
        tasks = [
            Task { @MainActor [weak self] in
                await follow(from: seenGuide, changed: { try await guide.changed(seen: $0) }) { _ in self?.scheduleRefresh() }
            },
            Task { @MainActor [weak self] in
                await follow(from: seenChannels, changed: { try await channels.changed(seen: $0) }) { _ in self?.scheduleRefresh() }
            },
            Task { @MainActor [weak self] in
                await follow(from: seenSession, changed: { try await vm.sessionChanged(seen: $0) }) { _ in self?.scheduleRefresh() }
            },
            Task { @MainActor [weak self] in
                await follow(from: seenFacade, changed: { try await vm.changed(seen: $0) }) { _ in self?.scheduleRefresh() }
            },
            // The channel's own player: its menus (tracks, picture, delays) read these parts. Without this loop a pick in an open
            // menu moved no mark until the menu was opened again.
            Task { @MainActor in await player.observe() },
        ]
    }

    func stopObserving() { tasks.forEach { $0.cancel() }; tasks = [] }

    /// The four observe loops fire together when the guide fills in (a change of the guide, the channels and the session at once):
    /// each used to rebuild every row on its own, on the main thread, so the grid stalled whenever something new came in. They now mark the model dirty and one refresh runs 40 ms after the first of the burst.
    private var refreshQueued = false
    private func scheduleRefresh() {
        guard !refreshQueued else { return }
        refreshQueued = true
        Task { @MainActor [weak self] in
            try? await Task.sleep(for: .milliseconds(40))
            self?.refreshQueued = false
            self?.refresh()
        }
    }

    /// Hands the core what arrived from another device, as far as its channel list knows the channels.
    private func takeHidden() {
        guard hiddenList.isWaiting else { return }
        let known = Set((channelsVm.miniList(group: "all") + channelsVm.hiddenChannels()).map(\.id))
        let due = hiddenList.due(known: known)
        guard !due.isEmpty else { return }
        persist(channelsVm.takeEffects())   // what the user did before is stored first
        for change in due { channelsVm.send(intent: .hide(channelId: change.id, hidden: change.hidden)) }
        persist(channelsVm.takeEffects(), storing: false)
    }

    func refresh() {
        takeHidden()
        // Every value is written only when it differs: @Observable notifies on each write, and the page stays built behind the
        // others once it was opened, so an unchanged re-read redrew the whole guide for nothing (F-47).
        put(\.guideState, guideVm.state().state)
        if editing { put(\.page, vm.page()) }
        put(\.body, guideVm.body())
        put(\.window, guideVm.window())
        put(\.ruler, guideVm.ruler())
        put(\.nowLabel, guideVm.nowLabel())
        put(\.days, guideVm.days())
        put(\.daySheetTitle, guideVm.daySheetTitle())
        put(\.daySheetFootnote, guideVm.daySheetFootnote())
        put(\.groups, channelsVm.groups())
        put(\.activeGroup, channelsVm.activeGroup())
        put(\.listView, channelsVm.view())
        let rows = channelsVm.rows(start: 0, count: channelsVm.rowCount())
        let rowsChanged = rows != channelRows
        if rowsChanged {
            channelRows = rows
            rowsById = Dictionary(rows.map { ($0.channel.id, $0) }, uniquingKeysWith: { first, _ in first })
            channelPositions = Dictionary(rows.enumerated().map { ($1.channel.id, UInt32($0)) },
                                          uniquingKeysWith: { first, _ in first })
        }
        // The dearest read: every channel's programmes, out of the core's cache on disk.
        if let rows = guideRead.rows(version: { guideVm.version() }, count: { guideVm.window().channels }, rowsChanged: rowsChanged,
                                     read: { guideVm.rows(start: 0, count: $0) }) {
            put(\.guideRows, rows)
            put(\.guideOrder, rows.map(\.channelId))
        }
        put(\.tabs, vm.state().tabs)
        put(\.busy, vm.state().busy)
        let session = vm.session()
        put(\.phase, session.phase)
        if case .playing(let id, _) = session.phase { put(\.playingRow, channelsVm.rowOf(channelId: id)) } else { put(\.playingRow, nil) }
        put(\.waitingForPicture, session.waitingForPicture)
        put(\.notices, session.notices)
        put(\.onNow, channelsVm.onNow())
        put(\.lastChannel, channelsVm.lastChannel())
        put(\.entry, channelsVm.entry())
        put(\.hits, channelsVm.search())
        put(\.searchRows, channelsVm.searchRows())
        put(\.hidden, channelsVm.hiddenChannels())
        put(\.favouritesOnServer, channelsVm.favouritesOnServer())
        persist(channelsVm.takeEffects())
    }

    private func put<T: Equatable>(_ path: ReferenceWritableKeyPath<TVLiveModel, T>, _ value: T) {
        if self[keyPath: path] != value { self[keyPath: path] = value }
    }

    /// Writes the settings the core hands back (local favourites on Plex, hidden channels) under the per-server key.
    /// `storing: false`: the list came from another device and is stored already.
    private func persist(_ effects: [LiveChannelsEffect], storing: Bool = true) {
        for effect in effects {
            switch effect {
            case .saveLocalFavourites(let ids): UserDefaults.standard.set(ids, forKey: "liveFavoritenLokal" + suffix)
            case .saveHidden(let ids):
                let list = hiddenList.saved(ids)
                if storing, ownerInFront { UserDefaults.standard.set(list, forKey: "liveVersteckt" + suffix) }
            case .saveSort(let key): UserDefaults.standard.set(key, forKey: "liveSortierung" + suffix)
            // The server refused the favourite: the strip every refused action uses, the words are the core's.
            case .favouriteRolledBack(_, let message): TileRequest.shared.message = message
            // Not used on Apple TV. No `default`: a new effect has to be answered here.
            case .tune, .noSuchChannel: break
            }
        }
    }

    /// The one way to the channel list: what the core asks to store for the intent is stored at once.
    private func send(_ intent: LiveChannelsIntent) {
        channelsVm.send(intent: intent)
        persist(channelsVm.takeEffects())
    }

    func markHintSeen() {
        hintSeen = true
        UserDefaults.standard.set(true, forKey: Self.hintKey)
    }

    func zapUp() { vm.sendSession(intent: .zapUp) }
    func zapDown() { vm.sendSession(intent: .zapDown) }
    func unhide(_ id: String) { setHidden(id, false) }
    func setFavourite(_ id: String) { send(.toggleFavourite(channelId: id)) }
    func setHidden(_ id: String, _ on: Bool) {
        guard ownerInFront else { return }
        send(.hide(channelId: id, hidden: on))
    }
    /// Every channel the edit page lists: visible rows plus the hidden ones.
    /// The entries of a channel's menu, from the core. The programme is the focused cell's, so there always is one to tell about.
    func channelMenu(_ channel: LiveChannelCard) -> [LiveChannelMenuEntry] {
        channelsVm.channelMenu(name: channel.name, favourite: channel.favourite, info: true, system: .here)
    }
    func allForEdit() -> [LiveChannelCard] { channelsVm.miniList(group: "all") + hidden }

    // MARK: Intents (forwarded)

    func open() {
        send(.open)
        guideVm.send(intent: .open)
        guideVm.send(intent: .visible(on: true))
        sendWindow()
        refresh()
    }

    /// The rows on screen, as last reported; the page opens on them again.
    @ObservationIgnored private var shownRows: Range<UInt32> = 0..<TVLiveModel.windowRows

    /// The list fetches now/next (the "Danach" line, later search hits) only for the rows it is told are on screen, and the guide
    /// the programmes only around them: without the guide's report every channel after the first page stayed empty (SP-176).
    /// The core brakes itself, so every step may report.
    private func sendWindow() {
        send(.window(first: shownRows.lowerBound, count: UInt32(shownRows.count)))
        guideVm.send(intent: .scrollTo(firstRow: shownRows.lowerBound, count: UInt32(shownRows.count)))
    }

    func close() {
        send(.visible(on: false))
        guideVm.send(intent: .visible(on: false))
    }

    /// "Sender bearbeiten" opens (`on`) or closes. It can be the first page that needs the channels, so it loads them itself.
    func edit(_ on: Bool) {
        guard on != editing else { return }
        editing = on
        if on {
            observesForEdit = tasks.isEmpty
            if observesForEdit { startObserving() }
            send(.open)
            listInSight("edit", true)
            refresh()
        } else {
            listInSight("edit", false)
            if observesForEdit { observesForEdit = false; stopObserving() }
        }
    }
    /// A place that shows channels came into sight or left it; the core renews the list while there is one.
    func listInSight(_ place: String, _ on: Bool) { send(.inUse(place: place, on: on)) }
    func refreshList() { send(.refresh) }

    func refreshGuide() { guideVm.send(intent: .refresh); send(.refresh) }
    func group(_ id: String) { send(.group(id: id)); guideVm.send(intent: .group(id: id)); if id != activeGroup { shownRows = 0..<Self.windowRows }; sendWindow() }
    func day(_ chip: LiveDayChip) { guideVm.send(intent: .day(dayStartUtcMs: chip.dayStartUtcMs)) }
    func jumpToNow() { guideVm.send(intent: .jumpToNow) }
    func search(_ text: String) { searchText = text; send(.search(text: text)); guideVm.send(intent: .search(text: text)); refresh() }
    func toggleFavourite(_ id: String) { send(.toggleFavourite(channelId: id)) }
    func hide(_ id: String) { setHidden(id, true) }
    func showAllGuide() { guideVm.send(intent: .jumpToNow) }
    /// The guide row of a channel (the guide's own order, which may differ from the channel list's).
    func rowIndex(of channelId: String) -> UInt32? { guideOrder.firstIndex(of: channelId).map { UInt32($0) } }
    func visibleChannelRows(_ ids: [String]) {
        let indexes = ids.compactMap { channelPositions[$0] }
        guard let rows = liveChannelViewport(rows: indexes, total: UInt32(channelRows.count)) else { return }
        shownRows = rows
        sendWindow()
    }
    func focused(row: UInt32) { guideVm.send(intent: .focused(row: row)) }
    func retry() { vm.sendSession(intent: .retry) }
    func stop() { vm.sendSession(intent: .stop) }
    func select(_ channelId: String) { vm.select(channelId: channelId) }
    func endOtherSession(_ id: String) { vm.endSession(sessionId: id) }

    // MARK: Reads for the screen

    func activate(row: UInt32, cell: UInt32) -> LiveActivation { guideVm.activate(row: row, cell: cell) }
    func detail(row: UInt32, cell: UInt32) -> LiveCellDetail? { guideVm.cellDetail(row: row, cell: cell) }
    func neighbour(row: UInt32, cell: UInt32, dir: LiveDir) -> LiveNeighbour { guideVm.neighbour(row: row, cell: cell, dir: dir) }
    func cellAt(row: UInt32, at: Int64) -> UInt32? { guideVm.cellAt(row: row, at: at) }
    func initialFocus() -> LiveFocus { guideVm.initialFocus() }
    func refocus(_ focus: LiveFocus) -> LiveFocus { guideVm.refocus(row: focus.row, cell: focus.cell) }
    func focusAt(row: UInt32, at: Int64) -> LiveFocus? { guideVm.focusAt(row: row, at: at) }
    func listFailureText(_ failure: LiveFailure) -> String { live.failureText(failure: failure) }
    func failureText(_ failure: LiveTuneFailure) -> LiveTuneFailureText { vm.tuneFailureText(failure: failure) }
    func menuChannels(group: String) -> [LiveChannelCard] { channelsVm.miniList(group: group) }
    func zapOrder() -> [String] { channelsVm.zapOrder() }
    func previous() -> LiveChannelCard? { channelsVm.previousChannel() }
    func goPrevious() { send(.previousChannel) }

    /// Whether the top bar shows the tab (the core's tab list decides).
    var showsTab: Bool { tabs.tabs.contains(.liveTv) }
}

/// The observe loop of one core part: waits for `changed(seen:)`, then runs `apply` (ends when the task is cancelled).
@MainActor
private func follow(
    from seen: UInt64, changed: @escaping @Sendable (UInt64) async throws -> Change, apply: @MainActor (Change) -> Void
) async {
    var seen = seen
    while !Task.isCancelled {
        let change: Change
        do { change = try await changed(seen) } catch is CancellationError { return } catch {
            // A transient error must not end the loop for good: wait a second and ask again from the same version.
            try? await Task.sleep(for: .seconds(1))
            continue
        }
        seen = change.version
        apply(change)
    }
}
