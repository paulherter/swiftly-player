import Foundation
import JellyfinKit
import SwiftUI

#if canImport(SwiftlyCore)
import SwiftlyCore
import SwiftlyDesign

/// **The movie/episode page's data owner: the core's `DetailVm`.**
///
/// The screens (iPhone and iPad, Apple TV, Mac) draw what the model's parts say (hero, play button, toggles, proof
/// row, cast, extras, similar, collections, watchers, file excerpt) and send intents back; which button state,
/// which versions, which menu entries, what a press on Play does and what a toggle writes is decided in the core.
/// What stays here is what only the platform can do: the `Item` the player and the download sheet are handed
/// (decoded from the core's own title JSON), the options the core cannot know (settings, devices, rights), and
/// the effects it queues for the host (open a trailer page, hand a title to another device, ...).
@MainActor
@Observable
final class DetailCore {
    let model: SwiftlyCore.DetailModel

    @ObservationIgnored private var cached: (key: UInt64, item: Item)?
    /// The list entry the page was opened with.
    @ObservationIgnored let listItem: Item

    /// `nil` when the core cannot serve this session (no account).
    init?(app: AppModel, item: Item) {
        guard let model = try? app.core.detail(session: app.session, tile: Self.tile(for: item, app: app)) else {
            return nil
        }
        self.model = model
        self.listItem = item
        // The options (viewers row, download field) are known before frame 1, so the rows they decide are in place at once.
        send(options: app)
    }

    /// The tile the page opens from. A download knows where the viewer stopped but not whether the title is on the watchlist
    /// (`isFavorite` is nil), and the core takes a tile with a state but without the mark as "not on it" (F-443). What the core
    /// stored of the title says so; nothing is asked for that.
    private static func tile(for item: Item, app: AppModel) -> SwiftlyCore.Tile {
        var tile = SwiftlyCore.Tile(standIn: item)
        guard let data = item.userData, data.isFavorite == nil else { return tile }
        var bare = tile
        bare.progress = nil
        bare.badges = []
        bare.facts.positionTicks = nil
        let stored = (try? app.core.detail(session: app.session, tile: bare))?.itemJSON()
            .flatMap { try? JSONDecoder().decode(Item.self, from: Data($0.utf8)) }
        if stored?.userData?.isFavorite == true { tile.badges.append(.favorite) }
        return tile
    }

    // MARK: The title

    /// The title as the player, the download sheet and the tile menu take it: the core's fresh copy (else the
    /// stored one, else the list entry), decoded once per change of the page.
    var item: Item {
        let key = model.hero.version &+ (model.actions.version << 20)
        if let cached, cached.key == key { return cached.item }
        let fresh =
            model.itemJSON().flatMap { try? JSONDecoder().decode(Item.self, from: Data($0.utf8)) } ?? listItem
        cached = (key, fresh)
        return fresh
    }

    /// The title's own plan, if the core holds one; saves the request on press.
    func plan(app: AppModel) -> PlaybackPlan? {
        let answer = model.planAnswer()
        // The page body asks for the plan in several places per pass; the JSON is decoded once per answer (and quality).
        if let planMemo, planMemo.answer == answer, planMemo.itemID == model.hero.id, planMemo.bitrate == app.profileBitrate {
            return planMemo.plan
        }
        let plan = PlaybackPlan.core(answer, itemID: model.hero.id, app: app)
        planMemo = (answer, model.hero.id, app.profileBitrate, plan)
        return plan
    }
    @ObservationIgnored private(set) var planMemo: (answer: SwiftlyCore.PlanOnly?, itemID: String, bitrate: Int, plan: PlaybackPlan?)?

    // MARK: Host knowledge

    #if os(iOS) || os(macOS)
    static let canOpenWeb = true
    #else
    static let canOpenWeb = false
    #endif

    /// The other devices a title can be handed to, as the core wants them.
    static func playOnDevices(_ app: AppModel) -> [SwiftlyCore.PlayOnDevice] {
        app.can(.playOnOtherDevice)
            ? PlayOutputs.shared.targets.compactMap(PlayOutput.init(session:)).map {
                SwiftlyCore.PlayOnDevice(id: $0.deviceID, name: $0.name)
            } : []
    }

    /// What the core cannot know: settings, rights, devices in reach. Sent again whenever one changes.
    func send(options app: AppModel) {
        let playOn = DetailCore.playOnDevices(app)
        let web = DetailCore.canOpenWeb
        model.setOptions(
            SwiftlyCore.DetailOptions(
                watchersShown: app.watchersShown, downloadButton: app.downloadButtonShow,
                maxBitrate: Int64(app.profileBitrate), canOpenWeb: web,
                onDevice: app.downloads.file(for: listItem.id) != nil, playOn: playOn,
                together: SharedModel.shared.mayCreate, continueWatching: false, inPlayer: false))
        model.setDownloaded(app.downloads.file(for: listItem.id) != nil)
    }

    /// Set once the load has been started, by `DetailWarm` ahead of the page or by `run`.
    @ObservationIgnored private var loadStarted = false

    /// Starts the load now (a film tile that rests under focus), so the rows are there when the page opens.
    func startLoad() {
        guard !loadStarted else { return }
        loadStarted = true
        model.load()
    }

    /// Loads (unless it already started), then keeps the parts current until the calling task is cancelled.
    func run(app: AppModel) async {
        send(options: app)
        startLoad()
        await model.observe()
    }

    /// Why the page could not be loaded at all (nothing but the list entry is on screen); `nil` otherwise.
    var trouble: Trouble? { model.hero.failure.map(Trouble.init) }

    // MARK: Intents the screens send

    func pressPlay(pick: String? = nil) -> PlayAction { model.play(pick: pick) }

    /// What a long press on Play lists: the versions with the default marked; empty when there is nothing to choose.
    func versions() -> [SwiftlyCore.VersionOption] { model.versionList }

    /// Settles after a refresh so a press on a title without known versions can decide again.
    func resolve(pick: String? = nil) async -> PlayAction {
        _ = await model.refreshSettled()
        return model.play(pick: pick)
    }
}

/// **Detail pages loaded ahead of the click** (Apple TV): a film tile that rests under focus starts its page's load, and the
/// page, when it opens, takes that core instead of making a cold one: header, chips and rows stand in the first frame.
/// The last few only, and none older than `maxAge` (the data would be stale).
@MainActor
enum DetailWarm {
    private static var cores: [(id: String, at: Date, core: DetailCore)] = []
    private static let maxAge: TimeInterval = 60

    static func prepare(_ item: Item, app: AppModel) {
        cores.removeAll { Date().timeIntervalSince($0.at) > maxAge }
        guard !cores.contains(where: { $0.id == item.id }), let core = DetailCore(app: app, item: item) else { return }
        core.startLoad()
        cores.append((item.id, Date(), core))
        if cores.count > 3 { cores.removeFirst() }
    }

    static func take(_ id: String) -> DetailCore? {
        guard let i = cores.firstIndex(where: { $0.id == id }) else { return nil }
        let hit = cores.remove(at: i)
        return Date().timeIntervalSince(hit.at) <= maxAge ? hit.core : nil
    }
}

// `Trouble` (why a page could not be shown, and what its error page offers) lives in the SwiftlyCore package
// (`Trouble.swift`) so a test can pin the state-to-icon-and-buttons mapping; the wording stays here.
extension Trouble {
    /// The heading and sentence of the whole-page error for this kind; `server` is the name or "Der Server". `address`: the whole
    /// address of that server, as the account has it; `nil` for a page of another one (Seerr).
    func copy(server: String, at address: URL? = nil) -> (title: LocalizedStringKey, text: LocalizedStringKey) {
        // Unreachable and server error keep the shipping wording; refused sign-in and unreadable answers get
        // their own, because "does it still run?" is the wrong question for them.
        switch self {
        // A server that says it is starting: the core's words, already in the language of the app.
        case .unreachable, .server:
            if let address, let start = serverStartWords(server: address.absoluteString) {
                ("\(start.title)", "\(start.text)")
            } else {
                ("Server ist abgetaucht", "\(server) antwortet nicht. Läuft er noch, oder hängt das WLAN?")
            }
        case .denied:
            ("Anmeldung abgelehnt", "\(server) hat die Anmeldung abgelehnt. Wechsel den Server oder melde dich neu an.")
        case .forbidden(let sentence):
            // The core's sentence, already in the language of the app; without one a short neutral line.
            ("Nicht verfügbar", sentence.map { LocalizedStringKey("\($0)") } ?? "Das hat nicht geklappt.")
        case .unreadable:
            ("Antwort unlesbar", "\(server) hat etwas geschickt, das die App nicht lesen kann. Versuch es gleich nochmal.")
        }
    }
}

extension PlaybackPlan {
    /// The plan a view model already holds (the server's, or the copy on the device's), as the player takes it.
    @MainActor
    static func core(_ answer: SwiftlyCore.PlanOnly?, itemID: String, app: AppModel) -> PlaybackPlan? {
        guard let answer,
            case .ready(let url, let method, let mediaSourceId, let playSessionId, let sourceJson) = answer,
            let sourceJson,
            let source = try? JSONDecoder().decode(MediaSource.self, from: Data(sourceJson.utf8)),
            let address = URL(string: url)
        else { return nil }
        let delivery: DeliveryMethod =
            switch method {
            case .directPlay: .directPlay
            case .directStream: .directStream
            case .transcode: .transcode
            }
        return PlaybackPlan.assembled(
            url: address, method: delivery, mediaSourceID: mediaSourceId, playSessionID: playSessionId,
            source: source, itemID: itemID, profile: .vlc(maxBitrate: app.profileBitrate))
    }
}

extension SwiftlyCore.Tile {
    /// The tile a detail/series view model starts from, made of what the app knows of the title.
    init(standIn item: Item) {
        var badges: [SwiftlyCore.Badge] = []
        if item.userData?.played == true { badges.append(.watched) }
        if item.userData?.isFavorite == true { badges.append(.favorite) }
        if let count = item.userData?.unplayedItemCount, count > 0 { badges.append(.unplayed(count: UInt32(count))) }
        self.init(
            id: item.id, rowKey: item.id, title: item.name, subtitle: nil,
            progress: item.userData?.playedPercentage.map { Float($0 / 100) }, image: nil, badges: badges,
            remaining: nil,
            facts: TileFacts(
                kind: item.type, name: item.name, year: item.productionYear.map(Int32.init),
                seriesId: item.seriesId, seasonId: item.seasonId,
                seasonNumber: item.parentIndexNumber.map(Int32.init),
                episodeNumber: item.indexNumber.map(Int32.init),
                childCount: item.childCount.map(Int32.init),
                // Where the user stopped, so the Play button is worded in the first frame ("Fortsetzen ab ...")
                // and not changed when the title arrives.
                positionTicks: item.userData?.playbackPositionTicks,
                runTimeTicks: item.runTimeTicks))
    }
}

// MARK: - Core parts as the existing components take them

extension PersonController {
    /// Details and filmography of the own server, then Seerr's (if connected); `titleVisible` loads more.
    func run(app: AppModel) async {
        try? await load()
        await app.seerr.start.wait()
        try? await loadSeerr(app.seerr.connected ? app.seerr.coreClient : nil)
    }
}

extension SwiftlyCore.PersonPage {
    var bannerURL: URL? { banner.flatMap { URL(string: $0) } }
    /// The Seerr titles as the Seerr tiles take them.
    var seerrHits: [JellyfinKit.SeerrHit] { requestableHits.map(SeerrCore.hit) }
}

extension Person {
    /// A cast head as the core names it. The cast tile carries only id, name and role.
    init(core cast: SwiftlyCore.CastTile) {
        self.init(id: cast.id, name: cast.name, role: cast.role, type: "Actor")
    }
}

extension Watcher {
    /// Jellyfin writes `LastPlayedDate` with seven fraction digits (`2026-09-03T14:10:09.2201736Z`), which a plain
    /// `ISO8601DateFormatter` rejects; the plain one stays for texts without a fraction.
    nonisolated(unsafe) private static let isoFraction: ISO8601DateFormatter = {
        let f = ISO8601DateFormatter()
        f.formatOptions = [.withInternetDateTime, .withFractionalSeconds]
        return f
    }()
    nonisolated(unsafe) private static let iso = ISO8601DateFormatter()

    /// A "Gesehen von" avatar as the core counted it.
    init(core tile: SwiftlyCore.WatcherTile) {
        let date = tile.lastWatched.flatMap { Self.isoFraction.date(from: $0) ?? Self.iso.date(from: $0) }
        self.init(
            userID: tile.userId, name: tile.name, imageTag: nil, playCount: Int(tile.playCount), lastWatched: date,
            progressPercent: tile.ring < 1 && tile.ring > 0 ? tile.ring * 100 : nil,
            watchedCount: tile.watchedCount.map(Int.init), totalCount: tile.totalCount.map(Int.init),
            imageURL: tile.image.flatMap { URL(string: $0.address) }, progressText: tile.progressText)
    }
}

#if !os(iOS)
extension View {
    /// **Long press on Play (the remote's select held on TV, a right click on the Mac): the versions, nothing else.**
    ///
    /// No cover, no watched mark, no play entry: only the title's versions in the server's order, the default one
    /// checked; a pick runs `pick` and starts that one. The core decides what is offered (`versions`); without a choice
    /// (one version, a copy on the device, versions not known yet) the list is empty and the long press does nothing.
    /// A tap on the button itself always starts the default (the button's own action). The iPhone's `PlayMenu` is the
    /// same rule as a touch menu.
    func versionMenu(
        _ versions: [SwiftlyCore.VersionOption], pick: @escaping (SwiftlyCore.VersionOption) -> Void
    ) -> some View {
        swiftlyContextMenu {
            ForEach(versions, id: \.id) { version in
                // A toggle shows the system check mark for the default; every row runs the pick.
                Toggle(isOn: Binding(get: { version.isDefault }, set: { _ in pick(version) })) {
                    Text(verbatim: version.label).lineLimit(1).truncationMode(.middle)
                }
                // On Apple TV VoiceOver found these rows without a name: say it on the row itself.
                .accessibilityLabel(Text(verbatim: version.label))
            }
        }
    }
}
#endif

#if os(iOS)
/// **The Play button: a tap starts the default version, a long press lists the versions.**
///
/// Nothing stands in front of Play any more (no page, no sheet). With several versions the button is a menu
/// with a primary action: a tap runs `start`, a long press opens the system menu anchored to the button, with
/// the versions in the server's order and the default one checked; a pick runs `pick` and starts that one. The
/// core decides what is offered (`versions`); without a choice (one version, a copy on the device, versions not
/// known yet) it is a plain button and a long press does nothing.
struct PlayMenu<Label: View>: View {
    let versions: [SwiftlyCore.VersionOption]
    let start: () -> Void
    let pick: (SwiftlyCore.VersionOption) -> Void
    @ViewBuilder let label: () -> Label
    /// Where the button is on screen (test builds log it with the press: which button a ghost tap really hit).
    @State private var frame: CGRect = .zero
    @State private var shownAt = Date()

    /// **Apple's own menu with a primary action**: a tap plays the default, a long press lists the versions.
    /// Before, the button carried two SwiftUI gestures of its own (a drag watcher against swipes and a long press for the
    /// versions), and each of them alone kept the title's cover from closing when the pull down began on Abspielen
    /// (simulator, `testPullDownFromPlayCloses`: 0 of 2 with either, 3 of 3 with neither). The system menu takes the long
    /// press itself and lets the cover's pull go; a drag across the button is the scroll view's and presses nothing.
    /// One view in every state: without versions the menu is empty and a long press opens nothing.
    var body: some View {
        SwiftlySystemMenu {
            ForEach(versions, id: \.id) { version in
                // A toggle shows the system check mark for the default and keeps its room free on every row (an icon of our own
                // indented the chosen row alone, F-226); every row runs the pick.
                Toggle(isOn: Binding(get: { version.isDefault }, set: { _ in pick(version) })) {
                    Text(verbatim: version.label).lineLimit(1).truncationMode(.middle)
                }
            }
        } label: {
            label()
        } primaryAction: {
            AppLog.writeOut(String(format: "[Tipp] Aktion Abspielen seite=%@ knopf=%.0f,%.0f,%.0f,%.0f", SwiftlyTouchTrace.pageState, frame.minX, frame.minY, frame.width, frame.height))
            start()
        }
        .menuStyle(.button)
        .onGeometryChange(for: CGRect.self) { $0.frame(in: .global) } action: { frame = $0 }
        .onAppear { shownAt = Date(); if !versions.isEmpty { AppLog.writeOut("[Versionen] \(versions.count) schon da beim Öffnen") } }
        .onChange(of: versions.count) { old, new in
            AppLog.writeOut(String(format: "[Versionen] %d -> %d nach %.0f ms", old, new, Date().timeIntervalSince(shownAt) * 1000))
        }
    }
}
#endif
#endif

