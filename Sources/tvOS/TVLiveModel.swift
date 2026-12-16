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
final class TVLiveModel {
    let vm: LiveTvVm
    let player: PlayerModel
    /// The picture surface the core's engine draws into (shown by `TVLivePlayerView`).
    let surface: VLCPlayerView

    // Mirrored parts. All reads go through the core; `refresh()` re-reads them when a version moved.
    private(set) var guideState: LiveGuideState = .idle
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
    private(set) var guideRows: [LiveGuideRow] = []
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
    private(set) var hidden: [LiveChannelCard] = []
    private(set) var favouritesOnServer = true
    /// The text in the search field (the core filters the list and the grid by it).
    private(set) var searchText = ""
    /// The one-time player hint (6 s) was shown once on this device.
    private(set) var hintSeen = UserDefaults.standard.bool(forKey: TVLiveModel.hintKey)

    static let hintKey = "liveHinweisGesehen"
    @ObservationIgnored private let channelsVm: LiveChannelsVm
    @ObservationIgnored private let suffix: String
    @ObservationIgnored private let guideVm: LiveGuideVm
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
        do {
            let live = try AppCore.shared.raw.liveTv(
                account: account, locale: AppCore.language, maxStreamingBitrate: 1_000_000_000)
            let prefs = CorePlaybackBackend.prefs(app)
            let vm = live.liveTvVm(
                engine: engine, prefs: prefs, sessionId: UUID().uuidString,
                tabs: AppTabInputs(
                    liveAvailable: false, liveEnabled: UserDefaults.standard.object(forKey: "liveAktiv") as? Bool ?? true, wide: true, watchlist: true, downloadsOn: false,
                    hidden: [], activeDownloads: 0),
                localFavourites: saved("liveFavoritenLokal", app), hidden: saved("liveVersteckt", app))
            port.feedLiveSession(vm, driver: engine)
            return TVLiveModel(live: live, vm: vm, surface: surface, app: app)
        } catch { return nil }
    }

    /// The settings the core asks the shell to keep (`liveFavoritenLokal`, `liveVersteckt`): per server, as a list.
    private static func saved(_ name: String, _ app: AppModel) -> [String] {
        UserDefaults.standard.stringArray(forKey: name + (app.session?.serverSuffix ?? "")) ?? []
    }

    private init(live: LiveTv, vm: LiveTvVm, surface: VLCPlayerView, app: AppModel) {
        self.suffix = app.session?.serverSuffix ?? ""
        self.live = live
        self.vm = vm
        self.surface = surface
        self.player = PlayerModel(vm: vm.player())
        self.channelsVm = vm.channels()
        self.guideVm = vm.guide()
        self.tabs = vm.state().tabs
        let accountKey = app.session.map { AppModel.liveTvKey($0) }
        Task { [weak self, weak app] in
            // The server decides whether the tab exists; the tab rule itself lives in `AppTabsVm`.
            let on = (try? await live.availability())?.enabled ?? false
            // The settings' "Funktionen" switch shows when the server offers Live TV, also while the switch is off.
            app?.liveTvOffered = on
            if let accountKey { UserDefaults.standard.set(on, forKey: accountKey) }
            self?.vm.sendTabs(intent: .liveAvailability(on: on))
            self?.refresh()
        }
    }

    /// The settings switch `liveAktiv` changed: the core's tab rule decides whether the tab stays (server offer and switch).
    func setSwitch(_ on: Bool) { vm.sendTabs(intent: .liveEnabled(on: on)); refresh() }

    /// Starts the observe loops, one per core part (cancelled by `stopObserving`).
    func startObserving() {
        stopObserving()
        let vm = vm, guide = guideVm, channels = channelsVm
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

    func refresh() {
        guideState = guideVm.state().state
        body = guideVm.body()
        window = guideVm.window()
        ruler = guideVm.ruler()
        nowLabel = guideVm.nowLabel()
        days = guideVm.days()
        daySheetTitle = guideVm.daySheetTitle()
        daySheetFootnote = guideVm.daySheetFootnote()
        groups = channelsVm.groups()
        activeGroup = channelsVm.activeGroup()
        listView = channelsVm.view()
        let count = window?.channels ?? 0
        channelRows = channelsVm.rows(start: 0, count: count)
        guideRows = guideVm.rows(start: 0, count: count)
        tabs = vm.state().tabs
        busy = vm.state().busy
        let session = vm.session()
        phase = session.phase
        waitingForPicture = session.waitingForPicture
        notices = session.notices
        onNow = channelsVm.onNow()
        lastChannel = channelsVm.lastChannel()
        entry = channelsVm.entry()
        hits = channelsVm.search()
        hidden = channelsVm.hiddenChannels()
        favouritesOnServer = channelsVm.favouritesOnServer()
        persist(channelsVm.takeEffects())
    }

    /// Writes the settings the core hands back (local favourites on Plex, hidden channels) under the per-server key.
    private func persist(_ effects: [LiveChannelsEffect]) {
        for effect in effects {
            switch effect {
            case .saveLocalFavourites(let ids): UserDefaults.standard.set(ids, forKey: "liveFavoritenLokal" + suffix)
            case .saveHidden(let ids): UserDefaults.standard.set(ids, forKey: "liveVersteckt" + suffix)
            case .saveSort(let key): UserDefaults.standard.set(key, forKey: "liveSortierung" + suffix)
            default: break
            }
        }
    }

    private func send(_ intent: LiveChannelsIntent) { persist(channelsVm.send(intent: intent)) }

    func markHintSeen() {
        hintSeen = true
        UserDefaults.standard.set(true, forKey: Self.hintKey)
    }

    func zapUp() { vm.sendSession(intent: .zapUp) }
    func zapDown() { vm.sendSession(intent: .zapDown) }
    func unhide(_ id: String) { send(.hide(channelId: id, hidden: false)) }
    func setFavourite(_ id: String) { send(.toggleFavourite(channelId: id)) }
    func setHidden(_ id: String, _ on: Bool) { send(.hide(channelId: id, hidden: on)) }
    /// Every channel the edit page lists: visible rows plus the hidden ones.
    func allForEdit() -> [LiveChannelCard] { channelsVm.miniList(group: "all") + hidden }

    // MARK: Intents (forwarded)

    func open() {
        send(.open)
        guideVm.send(intent: .open)
        channelsVm.send(intent: .visible(on: true))
        guideVm.send(intent: .visible(on: true))
        sendWindow()
        refresh()
    }

    /// The list fetches now/next (the "Danach" line, later search hits) only for the rows it is told are on screen.
    private func sendWindow() { send(.window(first: 0, count: Self.windowRows)) }

    func close() {
        channelsVm.send(intent: .visible(on: false))
        guideVm.send(intent: .visible(on: false))
    }

    func refreshGuide() { guideVm.send(intent: .refresh); channelsVm.send(intent: .refresh) }
    func group(_ id: String) { send(.group(id: id)); guideVm.send(intent: .group(id: id)); sendWindow() }
    func day(_ chip: LiveDayChip) { guideVm.send(intent: .day(dayStartUtcMs: chip.dayStartUtcMs)) }
    func jumpToNow() { guideVm.send(intent: .jumpToNow) }
    func search(_ text: String) { searchText = text; send(.search(text: text)); guideVm.send(intent: .search(text: text)); refresh() }
    func toggleFavourite(_ id: String) { send(.toggleFavourite(channelId: id)) }
    func hide(_ id: String) { send(.hide(channelId: id, hidden: true)) }
    func showAllGuide() { guideVm.send(intent: .jumpToNow) }
    func rowIndex(of channelId: String) -> UInt32? { channelRows.firstIndex { $0.channel.id == channelId }.map(UInt32.init) }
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
