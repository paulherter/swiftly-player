import Foundation
import Observation
import SwiftUI
import UIKit
import SwiftlyCore

/// **Live TV on iPhone and iPad: the one model over the core's `LiveTvVm` facade.**
///
/// Nothing is decided here. The core owns the channel list, the guide, the session and the player; this class
/// mirrors their parts into observable values (re-read when a core version moves) and forwards intents. One store
/// per account is shared by the tab, the Home shelf and the player.
@MainActor
@Observable
final class LiveStore: ChannelListHost {
    let vm: LiveTvVm
    /// The picture surface the core's engine draws into.
    let surface: VLCPlayerView
    let player: PlayerModel

    /// What the page shows: the core's one answer for the list, the guide grid and every notice (`LivePageState`).
    private(set) var page: LivePageState = .loading
    /// The proof states the core can show on demand (`-SwiftlyLiveState`, the gates): the core's page for a given list and guide state.
    func page(forcing list: LiveListView, _ guide: LiveGuideState?) -> LivePageState {
        vm.pageFor(list: list, guide: guide ?? guideState)
    }
    private(set) var guideState: LiveGuideState = .idle
    private(set) var body: LiveGuideBody = .grid
    private(set) var window: LiveGuideWindowPart?
    private(set) var ruler: [LiveRulerTick] = []
    private(set) var days: [LiveDayChip] = []
    private(set) var groups: [LiveChannelGroup] = []
    private(set) var activeGroup = ""
    private(set) var listView: LiveListView = .idle
    private(set) var channelRows: [LiveChannelRow] = []
    private(set) var guideRows: [LiveGuideRow] = []
    /// The channel rows by id (the page state names its rows by id).
    private(set) var rowsById: [String: LiveChannelRow] = [:]
    /// The row of the channel the player is on, whatever group is chosen (F-444).
    private(set) var playingRow: LiveChannelRow?
    @ObservationIgnored private var channelPositions: [String: UInt32] = [:]
    private(set) var busy: LiveBusy?
    private(set) var phase: LivePhase = .idle
    private(set) var waitingForPicture = false
    private(set) var notices: [LiveNotice] = []
    private(set) var onNow: [LiveOnNowCard] = []
    private(set) var lastChannel: LiveChannelCard?
    private(set) var hidden: [LiveChannelCard] = []
    private(set) var hits = LiveSearchHits(channels: [], airing: [], later: [])
    /// The channels the search finds in the whole list: the search page shows them whatever group the Live tab has chosen.
    private(set) var searchRows: [LiveChannelRow] = []
    private(set) var editList: [LiveEditEntry] = []
    private(set) var homeRail = LiveHomeRail(title: "", tiles: [])
    private(set) var shownDay: LiveDayChip?
    /// "Keine Programmdaten" and its hint, from the core.
    let noData: LiveNoData
    private(set) var available = false
    private(set) var searchText = ""
    /// "Aktualisiert vor …" from the core, `nil` until a list was fetched or read from the cache.
    private(set) var updatedText: String?

    @ObservationIgnored private var guideIndex: [String: Int] = [:]
    @ObservationIgnored private var guideChanged = false
    @ObservationIgnored private let live: LiveTv
    @ObservationIgnored private var account: AccountRef?
    @ObservationIgnored fileprivate var sessionToken = ""
    /// The app model, to take the signed-out path when the core reports a refused token (401).
    @ObservationIgnored private weak var app: AppModel?
    @ObservationIgnored private var expiredAskedAt: Date?
    @ObservationIgnored private let channelsVm: LiveChannelsVm
    @ObservationIgnored let guideVm: LiveGuideVm
    @ObservationIgnored private var tasks: [Task<Void, Never>] = []
    @ObservationIgnored private var searchTask: Task<Void, Never>?
    @ObservationIgnored private var gate = LiveObserverGate()
    @ObservationIgnored private var burst = LiveRefreshBurst()
    @ObservationIgnored private var guideRead = LiveGuideRead()
    @ObservationIgnored private let suffix: String
    /// The profile this store was made for (`Session.accountKey`). A store outlives a switch, the stored list does not: that is
    /// the list of the profile in front (F-405).
    @ObservationIgnored private var owner: String?
    private var ownerInFront: Bool { app?.session?.accountKey == owner }
    @ObservationIgnored private static var stores: [String: LiveStore] = [:]
    @ObservationIgnored private var hiddenList: LiveHiddenList
    /// Log bookkeeping only (what was said last, when something was asked): nothing here reaches the screen.
    @ObservationIgnored private var logged = LiveLogState()

    /// The store of the signed-in account (`nil` when the core cannot serve this session).
    static func shared(app: AppModel) -> LiveStore? {
        guard let session = app.session else { return nil }
        let key = session.accountKey
        // The store holds the core's account with the token it was built from. After Abmelden and a new sign-in the key is the
        // same but the token is not: the old store would keep asking with the dead token (guide "Keine Daten", no playback until
        // a restart). A new token builds a new store.
        if let have = stores[key], have.sessionToken == session.accessToken { return have }
        guard let made = LiveStore.make(app: app) else { return nil }
        made.sessionToken = session.accessToken
        stores[key]?.cancelLoops()
        stores[key] = made
        return made
    }

    /// The hidden channels of this account changed on another device; stored already (`AppModel.applySynced`).
    static func hiddenArrived(_ ids: [String], account: String) {
        guard let store = stores[account] else { return }
        store.hiddenList.arrived(ids)
        store.takeHidden()
    }
    #if DEBUG
    /// Tests only: the next `shared` is that of a new start.
    static func forgetAll() {
        stores.values.forEach { $0.cancelLoops() }
        stores = [:]
    }
    #endif

    private static func make(app: AppModel) -> LiveStore? {
        guard let account = AppCore.shared.account(app.session) else { return nil }
        let surface = VLCPlayerView()
        let request = EngineRequest(
            itemID: "", source: VLCPlayerView.fileSource(URL(string: "about:blank")!, nil), subtitleFiles: [])
        let port = CoreAetherPort(host: surface, request: request)
        let engine = PlayerEngineDriver(port: port)
        let suffix = app.session?.serverSuffix ?? ""
        let store = UserDefaults.standard
        let hidden = store.stringArray(forKey: "liveVersteckt" + suffix) ?? []
        do {
            let live = try AppCore.shared.raw.liveTv(
                account: account, locale: AppCore.language, maxStreamingBitrate: 1_000_000_000)
            let vm = live.liveTvVm(
                engine: engine, prefs: CorePlaybackBackend.prefs(app), sessionId: UUID().uuidString,
                tabs: AppTabInputs(
                    liveAvailable: false, liveEnabled: true, wide: false, watchlist: true, downloadsOn: false,
                    hidden: [], activeDownloads: 0),
                localFavourites: store.stringArray(forKey: "liveFavoritenLokal" + suffix) ?? [],
                hidden: hidden)
            port.feedLiveSession(vm, driver: engine)
            let made = LiveStore(live: live, vm: vm, surface: surface, suffix: suffix, hidden: hidden)
            made.account = account
            made.app = app
            made.owner = app.session?.accountKey
            return made
        } catch { return nil }
    }

    private init(live: LiveTv, vm: LiveTvVm, surface: VLCPlayerView, suffix: String, hidden: [String]) {
        self.live = live
        self.hiddenList = LiveHiddenList(hidden)
        self.vm = vm
        self.surface = surface
        self.suffix = suffix
        self.player = PlayerModel(vm: vm.player())
        self.channelsVm = vm.channels()
        self.guideVm = vm.guide()
        self.noData = vm.noDataTexts()
        watchSystem()
        Task { [weak self] in
            var on = false
            do {
                let access = try await live.availability()
                on = access.enabled
                LiveLog.access(access)
                if access.failure == .sessionExpired { self?.reportSessionExpired() }
            } catch {
                LiveLog.say("Zugriff: Abfrage fehlgeschlagen · \(error)")
            }
            self?.available = on
            self?.vm.sendTabs(intent: .liveAvailability(on: on))
            self?.refresh()
        }
    }

    /// A surface that shows live data asks for the observe loops under its name and drops them with `stopObserving`.
    func startObserving(_ owner: String) {
        if gate.hold(owner) { runLoops() } else if gate.shouldRun { refresh() }
    }

    func stopObserving(_ owner: String) {
        if gate.release(owner) { cancelLoops() }
    }

    /// Loops stop in the background and start again on return (the core moved on meanwhile: `runLoops` re-reads).
    private func setForeground(_ on: Bool) {
        if gate.setForeground(on) { if on { runLoops() } else { cancelLoops() } }
    }

    private func runLoops() {
        cancelLoops()
        let vm = vm, guide = guideVm, channels = channelsVm, player = player
        let seenSession = vm.sessionVersion(), seenGuide = guide.version(), seenChannels = channels.version()
        let seenFacade = vm.version()
        tasks = [
            Task { @MainActor [weak self] in
                await follow(from: seenGuide, changed: { try await guide.changed(seen: $0) }) { self?.scheduleRefresh() }
            },
            Task { @MainActor [weak self] in
                await follow(from: seenChannels, changed: { try await channels.changed(seen: $0) }) { self?.scheduleRefresh() }
            },
            Task { @MainActor [weak self] in
                await follow(from: seenSession, changed: { try await vm.sessionChanged(seen: $0) }) { self?.scheduleRefresh() }
            },
            Task { @MainActor [weak self] in
                await follow(from: seenFacade, changed: { try await vm.changed(seen: $0) }) { self?.scheduleRefresh() }
            },
            // The channel's own player: its menus (tracks, picture, delays) read these parts. Without this loop a pick in an open
            // menu moved no mark until the menu was opened again.
            Task { @MainActor in await player.observe() },
        ]
        refresh()
    }

    private func cancelLoops() { tasks.forEach { $0.cancel() }; tasks = [] }

    /// The four loops fire together while the guide fills in, and a scroll step or a typed word moves several parts at once. Each
    /// used to re-read every row on its own, on the main thread, so the grid and the search field stalled (SP-150). They now mark
    /// the store dirty and one refresh runs 40 ms after the first of the burst, as on Apple TV.
    private func scheduleRefresh() {
        guard burst.mark() else { return }
        Task { @MainActor [weak self] in
            try? await Task.sleep(for: .milliseconds(40))
            self?.burst.clear()
            self?.refresh()
        }
    }

    /// The one way to the channel list: what the core asks to store for the intent is stored at once.
    private func send(_ intent: LiveChannelsIntent) {
        channelsVm.send(intent: intent)
        carryOut()
    }

    /// Stores the lists the core hands back (hidden channels, local favourites on Plex) and says a refused favourite.
    /// `storing: false`: the list came from another device and is stored already.
    private func carryOut(storing: Bool = true) {
        let defaults = UserDefaults.standard
        for effect in channelsVm.takeEffects() {
            switch effect {
            case .saveLocalFavourites(let ids): defaults.set(ids, forKey: "liveFavoritenLokal" + suffix)
            case .saveHidden(let ids):
                let list = hiddenList.saved(ids)
                if storing, ownerInFront { defaults.set(list, forKey: "liveVersteckt" + suffix) }
            // The server refused the favourite: the strip every refused action uses, the words are the core's.
            case .favouriteRolledBack(_, let message): TileRequest.shared.message = message
            // Come from intents this app does not send. No `default`: a new effect has to be answered here.
            case .tune, .saveSort, .noSuchChannel: break
            }
        }
    }

    /// Hands the core what arrived from another device, as far as its channel list knows the channels.
    private func takeHidden() {
        guard hiddenList.isWaiting else { return }
        let known = Set((channelsVm.miniList(group: "all") + channelsVm.hiddenChannels()).map(\.id))
        let due = hiddenList.due(known: known)
        guard !due.isEmpty else { return }
        carryOut()   // what the user did before is stored first
        for change in due { channelsVm.send(intent: .hide(channelId: change.id, hidden: change.hidden)) }
        carryOut(storing: false)
    }

    func refresh() {
        carryOut()
        takeHidden()
        // Every value is written only when it differs: @Observable notifies on each write, so an unchanged re-read
        // (the core moves its version for any part) would redraw every row of the guide for nothing.
        put(\.guideState, guideVm.state().state)
        put(\.body, guideVm.body())
        let newWindow = guideVm.window()
        if newWindow != window { guideChanged = true }
        put(\.window, newWindow)
        put(\.ruler, guideVm.ruler())
        put(\.days, guideVm.days())
        put(\.groups, channelsVm.groups())
        put(\.activeGroup, channelsVm.activeGroup())
        put(\.listView, channelsVm.view())
        put(\.shownDay, guideVm.shownDay())
        put(\.page, vm.page())
        // The rows come from the channel list itself: the guide window has no channels until the programme answered.
        let count = channelsVm.rowCount()
        let rows = count > 0 ? channelsVm.rows(start: 0, count: count) : []
        let rowsChanged = rows != channelRows
        if rowsChanged {
            channelRows = rows
            rowsById = Dictionary(rows.map { ($0.channel.id, $0) }, uniquingKeysWith: { first, _ in first })
            channelPositions = Dictionary(rows.enumerated().map { ($1.channel.id, UInt32($0)) },
                                          uniquingKeysWith: { first, _ in first })
        }
        // The guide's rows of every channel come out of the core's cache on disk, the dearest read here: only when the guide or the
        // channel rows moved, not for a typed word or a change of the player's state. The version is taken before the read.
        if guideRead.needed(version: guideVm.version(), rowsChanged: rowsChanged) {
            let guide = count > 0 ? guideVm.rows(start: 0, count: count) : []
            if guide != guideRows {
                guideRows = guide
                guideIndex = Dictionary(guide.enumerated().map { ($1.channelId, $0) }, uniquingKeysWith: { first, _ in first })
                guideChanged = true
            }
        }
        put(\.busy, vm.state().busy)
        let session = vm.session()
        put(\.phase, session.phase)
        put(\.playingRow, tunedId.flatMap { channelsVm.rowOf(channelId: $0) })
        put(\.waitingForPicture, session.waitingForPicture)
        put(\.notices, session.notices)
        put(\.onNow, channelsVm.onNow())
        put(\.lastChannel, channelsVm.lastChannel())
        put(\.hidden, channelsVm.hiddenChannels())
        put(\.hits, channelsVm.search())
        put(\.searchRows, channelsVm.searchRows())
        put(\.editList, channelsVm.editList())
        put(\.homeRail, channelsVm.homeRail())
        put(\.updatedText, channelsVm.updatedText())
        logChanges()
    }

    private func put<T: Equatable>(_ path: ReferenceWritableKeyPath<LiveStore, T>, _ value: T) {
        if self[keyPath: path] != value { self[keyPath: path] = value }
    }

    // MARK: Intents

    /// `guide`: the name of the page that shows the guide, handed to `close` again. Search and the player open the store without one.
    func open(guide: String? = nil) {
        logged.pageVisible = true
        if let guide { gate.guideOpened(guide) }
        logged.guideAsked = Date()
        LiveLog.say("Seite offen · \(Self.orientationName())")
        send(.open); guideVm.send(intent: .open)
        guideVm.send(intent: .visible(on: true))
        sendWindow()
        refresh()
    }
    func close(guide: String) {
        let guideGone = gate.guideClosed(guide)
        // "Programm" over the Live TV page: the page under it closes, the guide stays on screen.
        guard guideGone else { return }
        logged.pageVisible = false
        LiveLog.say("Seite zu")
        // Drops typed digits. Whether the list goes on renewing itself is said by the places that show it (`listInSight`).
        send(.visible(on: false))
        guideVm.send(intent: .visible(on: false))
    }
    /// A place that shows channels came into sight or left it; the core renews the list while there is one.
    func listInSight(_ place: String, _ on: Bool) { send(.inUse(place: place, on: on)) }

    /// The rows on screen, as last reported; the page opens on them again.
    @ObservationIgnored private var shownRows: Range<UInt32> = 0..<liveWindowRows()

    /// The guide fetches the programmes of the rows it is told are in view, the list now/next (the "Danach" line) for the same
    /// rows. Reporting only the first screens left every channel after the second page empty (SP-176). The core brakes itself.
    private func sendWindow() {
        guideVm.send(intent: .scrollTo(firstRow: shownRows.lowerBound, count: UInt32(shownRows.count)))
        send(.window(first: shownRows.lowerBound, count: UInt32(shownRows.count)))
    }
    /// The grid's rows on screen (it scrolls by points, not by ids).
    func visibleRows(_ rows: Range<UInt32>) {
        guard rows != shownRows else { return }
        shownRows = rows
        sendWindow()
    }
    func visibleChannelRows(_ ids: [String]) {
        let indexes = ids.compactMap { channelPositions[$0] }
        guard let rows = liveChannelViewport(rows: indexes, total: UInt32(channelRows.count)) else { return }
        visibleRows(rows)
    }

    func refreshAll() {
        logged.guideAsked = Date()
        LiveLog.say("Neu laden angetippt · Liste \(LiveLog.name(listView)) · Programm \(LiveLog.name(guideState))")
        guideVm.send(intent: .refresh); send(.refresh)
    }
    func group(_ id: String) {
        send(.group(id: id)); guideVm.send(intent: .group(id: id))
        // The group already chosen, tapped again, moves no row.
        if id != activeGroup { shownRows = 0..<liveWindowRows() }
        sendWindow()
    }
    func day(_ chip: LiveDayChip) { logged.guideAsked = Date(); guideVm.send(intent: .day(dayStartUtcMs: chip.dayStartUtcMs)) }
    /// The programme on air at `at` (UTC ms) on a channel and the one after it, from the guide row the core serves.
    func programmes(of channelId: String, at: Int64) -> (now: LiveGuideCell?, next: LiveGuideCell?) {
        guard let position = guideIndex[channelId], position < guideRows.count else { return (nil, nil) }
        let row = guideRows[position]
        let real = row.cells.filter { if case .gap = $0.kind { return false } else { return true } }
        guard let index = real.firstIndex(where: { $0.start <= at && at < $0.end }) else { return (nil, nil) }
        return (real[index], index + 1 < real.count ? real[index + 1] : nil)
    }
    /// The ready range / "Danach" lines of a channel row from the core: `at` is `nil` for "Jetzt", else the chosen time (UTC ms).
    func rowTexts(of channelId: String, at: Int64?) -> LiveRowTexts? {
        guard let index = guideIndex[channelId] else { return nil }
        return guideVm.rowTexts(row: UInt32(index), at: at)
    }
    func jumpToNow() { guideVm.send(intent: .jumpToNow) }
    /// The search page's word: only the channel list searches (the guide's programme rows are not needed there),
    /// and a typed word waits out 300 ms so a burst of letters is one core search. An empty word clears at once.
    func searchChannels(_ text: String) {
        searchTask?.cancel()
        guard !text.isEmpty else { search(""); return }
        guard text != searchText else { return }
        searchTask = Task { [weak self] in
            try? await Task.sleep(for: .milliseconds(300))
            guard !Task.isCancelled, let self else { return }
            searchText = text
            send(.search(text: text))
        }
    }
    func search(_ text: String) {
        searchTask?.cancel()
        // The same word again (one letter typed, the search page left without a word) must not reach the guide: its version
        // moves on every search, and then the rows of every channel are read again on the main thread (SP-150).
        guard text != searchText else { return }
        searchText = text
        send(.search(text: text)); guideVm.send(intent: .search(text: text))
    }
    /// The entries of a channel's long-press menu, from the core.
    func channelMenu(_ row: LiveChannelRow) -> [LiveChannelMenuEntry] {
        channelsVm.channelMenu(name: row.channel.name, favourite: row.channel.favourite, info: row.now != nil, system: .here)
    }
    func toggleFavourite(_ id: String) { send(.toggleFavourite(channelId: id)) }
    func hide(_ id: String, hidden: Bool = true) {
        guard ownerInFront else { return }
        send(.hide(channelId: id, hidden: hidden))
    }
    func retry() {
        LiveLog.say("Nochmal versuchen angetippt · Phase \(LiveLog.name(phase))")
        vm.sendSession(intent: .retry)
    }
    func stop() {
        LiveLog.say("Player schliessen angefordert · Phase \(LiveLog.name(phase))")
        vm.sendSession(intent: .stop)
    }

    /// The channel on air can go to another device (the core hides it for Plex or while nothing is tuned).
    var canHandOver: Bool { if case .unavailable = vm.handoffState() { false } else { true } }

    /// "Übergeben an …": the core asks the server and answers `Sent` or `Failed`; the live session closes when it was sent.
    func handOver(deviceId: String, name: String) {
        guard let account else { return }
        Task { [vm] in
            guard let calls = try? AppCore.shared.raw.takeoverCalls(account: account) else { return }
            // The core closes the live session itself once the other device was told to play it.
            _ = try? await vm.handOver(calls: calls, deviceId: deviceId, name: name)
            vm.dismissHandoff()
        }
    }
    func zap(up: Bool) {
        LiveLog.say("Senderwechsel angefordert · \(up ? "hoch" : "runter") · von \(tunedId ?? "-")")
        vm.sendSession(intent: up ? .zapUp : .zapDown)
    }
    func select(_ channelId: String) {
        logged.tuneAt = Date()
        logged.firstFrameDone = false
        LiveLog.say("Einschalten angefordert · Sender \(channelId) · Sendung \(guideVm.airingId(channelId: channelId) ?? "-")")
        vm.select(channelId: channelId)
    }
    func endOtherSession(_ id: String) { vm.endSession(sessionId: id) }
    func goPrevious() { LiveLog.say("Zurueck zum letzten Sender angetippt"); send(.previousChannel) }
    func previous() -> LiveChannelCard? { channelsVm.previousChannel() }

    // MARK: Log

    private static func orientationName() -> String {
        let scene = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }.first
        return scene.map { $0.interfaceOrientation.isLandscape ? "quer" : "hoch" } ?? "?"
    }

    /// Foreground / background, rotation and Picture in Picture, said only while the page is on screen or a live session is open.
    private func watchSystem() {
        let center = NotificationCenter.default
        center.addObserver(forName: UIApplication.didEnterBackgroundNotification, object: nil, queue: .main) { [weak self] _ in
            MainActor.assumeIsolated {
                self?.setForeground(false)
                guard let self, self.logged.pageVisible || self.isOpen else { return }
                LiveLog.say("Hintergrund · Phase \(LiveLog.name(self.phase)) · Sender \(self.tunedId ?? "-")")
            }
        }
        center.addObserver(forName: UIApplication.willEnterForegroundNotification, object: nil, queue: .main) { [weak self] _ in
            MainActor.assumeIsolated {
                self?.setForeground(true)
                guard let self, self.logged.pageVisible || self.isOpen else { return }
                LiveLog.say("Vordergrund · Phase \(LiveLog.name(self.phase)) · Sender \(self.tunedId ?? "-")")
            }
        }
        UIDevice.current.beginGeneratingDeviceOrientationNotifications()
        center.addObserver(forName: UIDevice.orientationDidChangeNotification, object: nil, queue: .main) { [weak self] _ in
            MainActor.assumeIsolated {
                guard let self, self.logged.pageVisible || self.isOpen else { return }
                let device = UIDevice.current.orientation
                let name = device.isLandscape ? "quer" : device.isPortrait ? "hoch" : nil
                guard let name, name != self.logged.orientation else { return }
                self.logged.orientation = name
                LiveLog.say("Drehung · \(name) · \(self.isOpen ? "Player" : "Seite")")
            }
        }
        let previous = surface.onPiPStateChanged
        surface.onPiPStateChanged = { on in
            LiveLog.say("Bild im Bild \(on ? "gestartet" : "beendet")")
            previous?(on)
        }
    }

    /// The core classified a Live TV answer as 401: the token is gone. Not a missing right; the app's one signed-out check
    /// (`AppModel.tokenRejected`, which first asks the server whether the token still works) decides. At most every 30 s.
    private func reportSessionExpired() {
        if let at = expiredAskedAt, Date().timeIntervalSince(at) < 30 { return }
        expiredAskedAt = Date()
        LiveLog.say("Anmeldung abgelehnt (401) · Sitzung wird geprueft")
        app?.liveSessionRejected()
    }

    private func expiredNow() -> Bool {
        switch listView {
        case .failed(.sessionExpired), .stale(.sessionExpired): return true
        default: break
        }
        switch guideState {
        case .stale(_, .sessionExpired), .neverUpdated(.sessionExpired): return true
        default: break
        }
        if case .failed(_, .sessionExpired) = phase { return true }
        return false
    }

    /// One line per change of the list, the guide, the window and the session phase.
    private func logChanges() {
        if expiredNow() { reportSessionExpired() }
        let list = LiveLog.name(listView) + " · Seite \(LiveLog.name(page))"
        if list != logged.list {
            logged.list = list
            LiveLog.say("Liste: \(list)")
        }
        let guide = LiveLog.name(guideState)
        if guide != logged.guide {
            logged.guide = guide
            LiveLog.say("Programm: \(guide)")
        }
        if let window, guideChanged {
            guideChanged = false
            let programmes = guideRows.reduce(0) { total, row in
                total + row.cells.filter { if case .gap = $0.kind { false } else { true } }.count
            }
            let key = "\(window.window.origin)-\(window.window.end)-\(guideRows.count)-\(programmes)"
            if programmes > 0, key != logged.window {
                logged.window = key
                let ms = logged.guideAsked.map { Int(Date().timeIntervalSince($0) * 1000) }
                LiveLog.say("Programmfenster \(LiveLog.clock(window.window.origin)) bis \(LiveLog.clock(window.window.end)) · "
                    + "\(guideRows.count) Sender · \(programmes) Sendungen" + (ms.map { " · \($0) ms" } ?? ""))
            }
        }
        let phaseNow = LiveLog.name(phase)
        if phaseNow != logged.phase {
            logged.phase = phaseNow
            var line = "Player: \(phaseNow)"
            if case .failed(_, let failure) = phase { line += " · Ursache \(LiveLog.name(failure))" }
            if let id = tunedId, let old = logged.channel, old != id, isOpen { line += " · Senderwechsel von \(old) auf \(id)" }
            LiveLog.say(line)
        }
        if let id = tunedId { logged.channel = id } else if !isOpen { logged.channel = nil }
        if case .playing = phase, !waitingForPicture, !logged.firstFrameDone {
            logged.firstFrameDone = true
            let ms = logged.tuneAt.map { Int(Date().timeIntervalSince($0) * 1000) }
            LiveLog.say("Erstes Bild" + (ms.map { " nach \($0) ms" } ?? "") + " · Sender \(tunedId ?? "-")")
        }
    }

    // MARK: Reads

    func activate(row: UInt32, cell: UInt32) -> LiveActivation { guideVm.activate(row: row, cell: cell) }
    func detail(row: UInt32, cell: UInt32) -> LiveCellDetail? { guideVm.cellDetail(row: row, cell: cell) }
    /// The core's words for a failed list load (in the user's language).
    func listFailureText(_ failure: LiveFailure) -> String { live.failureText(failure: failure) }
    func failureText(_ failure: LiveTuneFailure) -> LiveTuneFailureText { vm.tuneFailureText(failure: failure) }
    /// What airs now on a channel (genre, text): the guide's cell, else what the channel list knows.
    func nowInfo(_ channelId: String) -> LiveCellDetail? { vm.nowInfo(channelId: channelId) }
    /// The detail of a programme that starts later, from a search hit.
    func detail(of hit: LiveProgramHit) -> LiveCellDetail { vm.hitDetail(hit: hit) }
    func menuChannels() -> [LiveChannelCard] { channelsVm.miniList(group: activeGroup) }
    func row(of channelId: String) -> LiveChannelRow? { playingRow?.channel.id == channelId ? playingRow : rowsById[channelId] }

    /// The channel the session is on or opening, if any.
    var tunedId: String? {
        switch phase {
        case .selecting(let id), .opening(let id), .playing(let id, _), .retuning(let id, _), .failed(let id, _): id
        default: nil
        }
    }
    var isOpen: Bool { if case .idle = phase { false } else if case .closing = phase { false } else { true } }
}

@MainActor
private func follow(
    from seen: UInt64, changed: @escaping @Sendable (UInt64) async throws -> Change, apply: @MainActor () -> Void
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
        apply()
    }
}

/// Shows the open live session over the whole shell (tab or Home shelf) in the app's one player, `PlayerScreen` in live mode.
struct LiveSessionCover: ViewModifier {
    let model: AppModel
    @State private var store: LiveStore?
    func body(content: Content) -> some View {
        content
            .task(id: "\(model.session?.accountKey ?? "")\(model.liveTvOn)") {
                // The cover needs the loops only while a session is open; the pages hold them for what they show.
                if !model.liveTvOn { store?.stopObserving("cover") }
                store = model.liveTvOn ? LiveStore.shared(app: model) : nil
            }
            .onChange(of: store?.isOpen ?? false) { _, open in
                if open { store?.startObserving("cover") } else { store?.stopObserving("cover") }
            }
            #if DEBUG
            // Proof hook: `-SwiftlyLiveTune 2` tunes the second channel of the list once the channels are there; a non-number (`-SwiftlyLiveTune "ZDF"`) picks the channel of that name.
            .task(id: store != nil) {
                let args = ProcessInfo.processInfo.arguments
                guard let store, let at = args.firstIndex(of: "-SwiftlyLiveTune"), at + 1 < args.count else { return }
                let want = args[at + 1], number = Int(want)
                store.open()
                for _ in 0..<60 {
                    try? await Task.sleep(for: .milliseconds(500))
                    let channels = store.menuChannels()
                    if let number, channels.count >= number { store.select(channels[number - 1].id); return }
                    if number == nil, let hit = channels.first(where: { $0.name.caseInsensitiveCompare(want) == .orderedSame }) { store.select(hit.id); return }
                }
            }
            #endif
            .modifier(LivePlayerCarrier(model: model, store: store))
    }
}

/// **The live player opens like a film's**: on iPhone in the same own frame (`PlayerFrame`), which also turns back to portrait
/// before it fades out instead of rotating the app on the way out. iPad uses the same frame, as `playerCover` does.
private struct LivePlayerCarrier: ViewModifier {
    let model: AppModel
    let store: LiveStore?
    @AppStorage("querformatFest") private var landscapeFixed = true
    /// The player on screen, or the one that waits, is this session's (a film's frame is never closed from here). A new one per
    /// opening: the player before ends late and must not stop the session its successor shows.
    @State private var opening: UUID?

    func body(content: Content) -> some View {
        content.onChange(of: store?.isOpen ?? false) { _, open in
            if open, let store {
                let mine = UUID()
                opening = mine
                PlayerFrame.showItem(AnyView(PlayerScreen(model: model, live: store).preferredColorScheme(.dark).appOverlayLook()),
                                     landscapeFixed: landscapeFixed) {
                    guard opening == mine else { return }
                    opening = nil
                    if store.isOpen { store.stop() }
                }
            } else if !open, opening != nil {
                PlayerFrame.callOffWaitingLive()
                // Still set: its player did not wait, it is on screen.
                if opening != nil, PlayerFrame.active?.isOpen ?? true { PlayerFrame.closeActive() }
            }
        }
    }
}
extension View { func liveSessionCover(_ model: AppModel) -> some View { modifier(LiveSessionCover(model: model)) } }

/// What was logged last, so every line says a change once.
private struct LiveLogState {
    var list = "", guide = "", window = "", phase = "idle", orientation = ""
    var channel: String?
    var pageVisible = false
    var guideAsked: Date?
    var tuneAt: Date?
    var firstFrameDone = false
}

/// **The `[LiveTV]` lines in `swiftly.log`.** No tokens, no addresses, no names: ids, states and milliseconds only.
private enum LiveLog {
    static func say(_ text: String) { AppLog.writeOut("[LiveTV] " + text) }

    /// The server's answer to "may this account use Live TV", so a missing right shows in the log.
    static func access(_ access: LiveAvailability) {
        if let failure = access.failure {
            let right = (failure == .noLiveTv || failure == .needsPremiere) ? " · KEIN RECHT (Server lehnt Live TV ab, z. B. 403)"
                : failure == .sessionExpired ? " · ANMELDUNG ABGELEHNT (401)" : ""
            say("Zugriff: abgelehnt · \(name(failure))\(right)")
        } else {
            say("Zugriff: \(access.enabled ? "erlaubt" : "Live TV aus") · Tuner \(access.tunerCount.map(String.init) ?? "?")")
        }
    }

    nonisolated(unsafe) private static let clockFormat: DateFormatter = {
        let format = DateFormatter()
        format.dateFormat = "dd.MM. HH:mm"
        return format
    }()

    static func clock(_ ms: Int64) -> String {
        clockFormat.string(from: Date(timeIntervalSince1970: TimeInterval(ms) / 1000))
    }

    static func name(_ value: LiveListView) -> String {
        switch value {
        case .idle: "idle"
        case .loading: "laedt"
        case .rows: "geladen"
        case .emptyGroup: "leer (Gruppe)"
        case .noChannels: "leer (keine Sender)"
        case .allHidden: "leer (alle versteckt)"
        case .stale(let failure): "Fehler, Cache bleibt · \(name(failure))"
        case .offline: "offline"
        case .backOnline: "wieder online"
        case .failed(let failure): "Fehler · \(name(failure))"
        }
    }
    static func name(_ value: LivePageState) -> String {
        switch value {
        case .loading: "laedt"
        case .rows(let page): "\(page.count) Sender"
        case .search: "Suche"
        case .empty: "leer"
        case .allHidden: "alle versteckt"
        case .noSearchHits: "nichts gefunden"
        case .offline: "offline"
        case .error: "Fehler"
        }
    }
    static func name(_ value: LiveGuideState) -> String {
        switch value {
        case .idle: "idle"
        case .loading: "laedt"
        case .cached(let refreshing, _): refreshing ? "Cache, aktualisiert" : "Cache"
        case .live: "aktuell"
        case .stale(_, let failure): "veraltet · \(name(failure))"
        case .neverUpdated(let failure): "nie geladen · \(name(failure))"
        case .offline(let hasCache, _): "offline" + (hasCache ? " (Cache)" : "")
        case .empty: "leer"
        case .noLiveTv(let failure): "kein Live TV · \(name(failure))"
        }
    }
    static func name(_ value: LiveFailure) -> String {
        switch value {
        case .offline: "offline"
        case .server: "Serverfehler"
        case .unreadable: "Antwort unlesbar"
        case .noLiveTv: "kein Recht / Live TV nicht frei"
        case .sessionExpired: "Anmeldung abgelehnt (401)"
        case .needsPremiere: "Premiere noetig"
        }
    }
    static func name(_ value: LivePhase) -> String {
        switch value {
        case .idle: "idle"
        case .selecting: "waehlt"
        case .opening: "oeffnet"
        case .playing: "spielt"
        case .retuning(_, let attempt): "neu einschalten \(attempt)"
        case .failed: "gescheitert"
        case .closing: "schliesst"
        }
    }
    static func name(_ value: LiveTuneFailure) -> String {
        switch value {
        case .tunerBusy(_, let canEnd): "Tuner belegt" + (canEnd ? " (beendbar)" : "")
        case .sourceDown: "Quelle down"
        case .notFound: "nicht gefunden"
        case .denied: "KEIN RECHT (abgelehnt, 403)"
        case .sessionExpired: "ANMELDUNG ABGELEHNT (401)"
        case .timeout: "Zeitueberschreitung"
        case .server(let status): "Server \(status)"
        case .offline: "offline"
        case .stale: "veraltet"
        }
    }
}
