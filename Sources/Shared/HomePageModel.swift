import Foundation
import JellyfinKit
import Observation
import SwiftUI
#if canImport(SwiftlyCore)
import SwiftlyCore
#endif

/// What the home page shows and how it loads it - for both platforms.
///
/// Used to exist twice, nearly identical, in `HomeView`: once iPhone, once
/// TV. "Nearly" is the danger - if one side changes the order or fallback
/// behaviour, the other does not notice. So loading lives here and the views
/// only display.
@MainActor
@Observable
final class HomeModel {
    private(set) var continueWatching: [Item] = []
    private(set) var nextEpisode: [Item] = []
    private(set) var recent: [Item] = []
    /// Only filled when `AppModel.newAccessDisconnected` is on.
    ///
    /// **Separate instead of additional.** When the setting is on, this pair
    /// replaces the `recent` row; when off it stays empty and nothing is fetched
    /// for it. So the setting costs nothing while unused - and tvOS and macOS,
    /// which share this model, notice nothing.
    private(set) var newMovies: [Item] = []
    private(set) var newSeries: [Item] = []
    /// New anime, split off the new series by the core. Only the Rust core fills it.
    private(set) var newAnime: [Item] = []
    /// The core's facts line per title id, the words the title's own page opens with (`TileDetails.detailsLine`):
    /// the TV's Start hero shows them, so the line stands identical before and after a tile is opened.
    private(set) var factsLines: [String: String] = [:]
    #if os(tvOS)
    /// The header facts already known per title id: a fresh core answer (coming back from a detail page) builds new
    /// stand-ins, and without these the stars, age and description blinked out until the facts were asked again.
    private var headerDetails: [String: SwiftlyCore.TileDetails] = [:]
    #endif
    /// The chosen genres as their own rows - only when there are no chips.
    private(set) var genreRails: [GenreRail] = []
    /// The titles on this device while the server does not answer ("Geladen", core rail `downloaded`, B23): the first row.
    private(set) var downloadedRail: GenreRail?
    /// The picture saved beside a download, for the tiles of `downloadedRail`; asked when the row is built, so a picture
    /// caught up later counts too.
    @ObservationIgnored private var savedCover: (String) -> URL? = { _ in nil }

    /// The chosen libraries and collections as their own rows. Shown in the
    /// order of the choice (`libraryRails(fuer:)`), not of the fetch.
    private(set) var libraryRails: [Home.LibraryRail] = []

    /// The rows for the **current** choice: what is no longer chosen drops out
    /// at once, even if the next fetch is still running.
    func libraryRails(for choice: [StartLibrary]) -> [Home.LibraryRail] {
        let je = Dictionary(libraryRails.map { ($0.id, $0) }, uniquingKeysWith: { a, _ in a })
        return choice.compactMap { je[$0.id] }
    }

    private func adoptLibraryNames(_ model: AppModel) {
        for rail in libraryRails where !rail.name.isEmpty {
            guard let at = model.startLibraries.firstIndex(where: { $0.id == rail.id }),
                  model.startLibraries[at].name != rail.name else { continue }
            let old = model.startLibraries[at]
            model.startLibraries[at] = StartLibrary(id: old.id, name: rail.name,
                                                    collection: old.collection)
        }
    }

    struct GenreRail: Identifiable {
        let name: String
        let items: [Item]
        var id: String { name }
    }
    /// **Where the page stands.** One value instead of three flags; every change goes through ``reset()``,
    /// ``markLoaded()`` or ``settle(disrupted:trouble:)``. Whether a loaded page shows rows or "nothing here" is
    /// decided by the rows (``allEmpty``), so it can change after loading (a removed last tile) without a transition.
    enum HomeState: Equatable {
        /// Nothing fetched yet: the page shows its placeholders.
        case loading
        /// An answer arrived.
        case loaded
        /// None of the three calls got through - so it is the server, not an empty library. The rows (if any) stay.
        /// The cause drives the page's own wording.
        case disrupted(Trouble)
    }
    private(set) var phase = HomeState.loading
    /// A model that never fetches: its state stays as built (a gate cell or a test hosts it). Always false in the app.
    @ObservationIgnored private(set) var held = false
    var loaded: Bool { phase != .loading }
    var disrupted: Bool { if case .disrupted = phase { true } else { false } }
    /// The page has its answer and no error over it: only then the gift sheet and "What's new" may come (they covered the
    /// error page's own button, F-225).
    var standsForSheets: Bool { phase == .loaded }
    /// Why it is disrupted; `.unreachable` unless the core named another reason.
    var trouble: Trouble { if case .disrupted(let cause) = phase { cause } else { .unreachable } }

    /// Back to "nothing loaded yet".
    func reset() { phase = .loading }
    /// An answer arrived; a disruption already noted stays.
    func markLoaded() { if phase == .loading { phase = .loaded } }
    /// The end of a run: it got through (`disrupted: false`) or not. Without a named cause the last one stays.
    func settle(disrupted: Bool, trouble: Trouble? = nil) {
        phase = disrupted ? .disrupted(trouble ?? self.trouble) : .loaded
    }

    #if canImport(SwiftlyCore)
    /// Where the core's page stands. A try that is still on its way leaves a disruption in place, so the notice does not
    /// blink off and on with every try (F-341); the answer that got through takes it away.
    func settle(after status: SwiftlyCore.Status, trouble: Trouble) {
        if status == .loading, disrupted { return }
        settle(disrupted: status == .offline, trouble: status == .offline ? trouble : .unreachable)
    }
    #endif
    /// The server is away: the page asks again by itself.
    var silent: Bool { disrupted && trouble.mayPass }

    /// When last fetched. Basis for `Refresh`.
    ///
    /// **Set only on success.** A load attempt where nothing arrived does not
    /// make the rows fresh - otherwise after a server outage the data counts as
    /// current for half a minute though it is unchanged and old.
    private(set) var lastLoaded: Date?

    /// The Rust core's bridge and the tile data it delivered, rail by rail and by title id. Both stay
    /// empty where the old loading serves the session (`AppModel.coreServes`); see `loadRust`.
    #if canImport(SwiftlyCore)
    private var rustFeed: RustHomeFeed?
    /// The one watcher of the core model's hints. Its Task ends with the page model (`NoticeWatch.deinit`) and when
    /// the core model is replaced.
    @ObservationIgnored private var noticeWatch: NoticeWatch?
    /// Weak: a replaced core model may go away, and a new one at the same address must still get its watcher.
    @ObservationIgnored private weak var watchedHome: SwiftlyCore.HomeModel?
    #endif
    /// Set by the page: runs a change of the rows with the page's own motion (the rollback of a refused removal).
    @ObservationIgnored var rowMotion: ((() -> Void) -> Void)?
    private var rustLooks: [String: [String: RustTileLook]] = [:]
    /// The one row a small server shows instead of the discovery rows (title from the core).
    struct SmallRow { let title: String; let items: [Item] }
    /// Written only by `adoptRustNow`; settable inside the module so a test can stand in for the core.
    var smallRow: SmallRow?

    /// **How many runs are in flight.** Only for
    /// ``needsRefresh``: while one runs, nothing is due.
    private var runningRuns = 0

    /// Which account state the content belongs to.
    private var forAccount = 0
    /// The account the chosen library rows were fetched for (core path).
    private var forAccountLibraries = 0
    /// Counts every load run. **Only the latest writes.** Triggers come from
    /// several places - account switch, setting, return from the player,
    /// pull to refresh - and runs overtake each other: an older one arriving later
    /// would overwrite the newer state, after an account switch even with the
    /// previous account's.
    private var run = 0

    /// **Genre rows count too.** Someone who hides all fixed rows and shows only
    /// genres has a full home page - without this line the empty state would
    /// appear on top.
    var allEmpty: Bool {
        continueWatching.isEmpty && nextEpisode.isEmpty
            && recent.isEmpty && newMovies.isEmpty && newSeries.isEmpty && newAnime.isEmpty
            && genreRails.allSatisfy { $0.items.isEmpty }
            && libraryRails.isEmpty
            && (smallRow?.items.isEmpty ?? true)
    }

    /// The state belongs to a previous account - the home page was not in the
    /// tree during the switch and did not notice.
    func outdated(_ model: AppModel) -> Bool { forAccount != model.accountSwitch }

    func load(_ model: AppModel) async {
        guard !held else { return }
        let itAccount = model.accountSwitch
        runningRuns += 1
        defer { runningRuns -= 1 }
        run += 1
        let myOwn = run
        /// After every `await`: does this run still apply?
        func applies() -> Bool { myOwn == run && itAccount == model.accountSwitch }
        // **Empty immediately after an account switch**, not only when the answer
        // arrives. Until then the previous account's home page sat under the new
        // profile image and then changed row by row. Now the placeholders show and
        // the new account fades in in one go (see below).
        if itAccount != forAccount, loaded || !allEmpty { wipe() }
        // **First the last-time state, then the server** - see
        // `HomeStore`. Only while nothing is shown yet: on refresh the old
        // state stays until the new one arrives anyway.
        if !loaded, allEmpty, let account = model.session?.accountKey,
           let store = await Self.storeRead(account) {
            guard applies() else { return }
            // **Stored rows stand in the first frame, no fade.** They are not news, the user saw them last time;
            // the page's `.animation(value: loaded)` / genre / library fades are for rows that arrive later.
            if allEmpty {
                var instant = Transaction()
                instant.disablesAnimations = true
                withTransaction(instant) { previewShow(store, model: model) }
            }
            forAccount = itAccount
        }
        if model.views.isEmpty {
            await model.loadViews()
        } else if !loadedServer {
            // The libraries came from storage: fetch fresh, but do not wait for it -
            // the rows only need their IDs.
            Task { await model.loadViews() }
        }
        guard applies() else { return }
        // Without a client nothing arrived - as before, when the helpers returned `nil`.
        guard let client = model.client else {
            settle(disrupted: !Task.isCancelled)
            return
        }
        let disconnected = model.newAccessDisconnected

        // **The genre rows run alongside, not afterwards.**
        //
        // Their fetch used to be at the end of this function and only started once
        // the fixed rows were already there - so **after** a full network round trip.
        // On the device: you scroll down, nothing is there, and eventually the last
        // category appears all at once.
        //
        // The idea behind it was right - the fixed rows should appear first - but
        // "show first" is not the same as "fetch first". `async let` starts the fetch
        // immediately and is only collected below: the fixed rows appear first as
        // before, but the genres arrive a round trip earlier.
        async let genres = model.genreChipsShown ? [] :
            HomeLoader.genreRails(from: client, names: model.startGenres)
                .map { GenreRail(name: $0.name, items: $0.items) }

        // **The library rows run alongside likewise**, all at once and at most once
        // per run. A library that no longer exists or does not belong to the profile
        // returns nothing and silently drops out.
        let choice = model.startLibraries
        async let libraryState: [Home.LibraryRail] = choice.isEmpty ? [] :
            HomeLoader.libraryRails(from: client, choice: choice)

        // **The rule lives in the package** (`HomeLoader`), shared with
        // Linux/Windows and Android. Here only the transfer into state - with the same
        // distinction as before: if a fetch did not get through, the old state stays,
        // except after an account switch.
        let state = await HomeLoader.load(from: client, .init(
            disconnected: disconnected,
            filmLibrary: model.startLibrary(art: "movies")?.id,
            seriesLibrary: model.startLibrary(art: "tvshows")?.id,
            genres: nil,
            untilFromContinueWatching: continueWatching))
        guard applies() else { return }
        // **Cancelled does not mean "server silent".** Otherwise all fetches would
        // count as `nil`: `loaded = true`, empty rows and "Nothing here yet" until
        // the `task` restart completes.
        guard !Task.isCancelled else { return }
        // **On first appearance, everything in one go.** If nothing is shown yet -
        // first launch or fresh after an account switch - the page also waits for the
        // genres instead of pushing them under the fixed rows a moment later. They run
        // alongside anyway (above); when refreshing a standing page they still arrive later.
        let firstMal = !loaded
        let preOff: [GenreRail]? = firstMal ? await genres : nil
        let preOffLibraries: [Home.LibraryRail]? = firstMal ? await libraryState : nil
        guard applies() else { return }
        let change = itAccount != forAccount
        forAccount = itAccount
        func adopt(_ new: [Item]?, _ alt: [Item]) -> [Item] {
            new ?? (change ? [] : alt)
        }
        continueWatching = adopt(state.continueWatching, continueWatching)
        nextEpisode = adopt(state.nextEpisode, nextEpisode)
        if disconnected {
            recent = []
            newMovies = adopt(state.newMovies, newMovies)
            newSeries = adopt(state.newSeries, newSeries)
        } else {
            newMovies = []
            newSeries = []
            newAnime = []
            recent = adopt(state.recent, recent)
        }
        let disrupted = !Task.isCancelled && state.disrupted
        // If only one of the fixed fetches did not get through, the old state stays
        // - and does not count as fresh: the next return fetches again instead of
        // keeping the stale row past the deadline.
        let partFailure = state.continueWatching == nil || state.nextEpisode == nil
        if !disrupted, !partFailure { lastLoaded = Date() }
        settle(disrupted: disrupted)
        // **And the old state stays until the new one is there.**
        //
        // Refreshing used to clear the list and then refill it - the rows vanished
        // and returned every time you scrolled up and down again. This is the same
        // distinction `adopt` makes for all other rows: an empty result after an
        // account switch means empty, otherwise it means "the fetch did not get through".
        if let preOff {
            genreRails = preOff
        } else {
            let freshOnes = await genres
            guard applies() else { return }
            if !freshOnes.isEmpty || change || model.genreChipsShown { genreRails = freshOnes }
        }
        if let preOffLibraries {
            libraryRails = preOffLibraries
        } else {
            let freshOnes = await libraryState
            guard applies() else { return }
            if !freshOnes.isEmpty || change || choice.isEmpty { libraryRails = freshOnes }
        }
        adoptLibraryNames(model)
        // **Not on TV.** Prefetching fills the cache that
        // `SeriesCache.series(fuer:with:)` reads - and only iPhone, iPad and Mac do
        // that, on the way from an episode to its series. tvOS goes via
        // `SeriesCache.state` and `Item.preCommonSeries`. Measured in the tvOS
        // simulator: 18 individual `Items/<id>` requests at the same time as the
        // first posters, whose result nobody read.
        if !disrupted {
            loadedServer = true
            if let account = model.session?.accountKey { storeWrite(account, model: model) }
            // Collections and shares of mixed libraries up front - otherwise the detail
            // page shows its collection row only after two more fetches.
            Task { await model.offeringLoad() }
        }
        #if !os(tvOS)
        SeriesCache.shared.prefetch(
            continueWatching + nextEpisode + recent + newSeries + newAnime, with: model)
        #else
        // **Where to continue is already in these rows** - the episode in "Next
        // up" and "Continue watching" is the server's. The series page's main button
        // can name it immediately. Continue watching last: a started episode wins.
        SeriesCache.shared.nextRemember(from: nextEpisode)
        SeriesCache.shared.nextRemember(from: continueWatching)
        // **Bundled on TV, one request per row** - for the details line in the
        // header. Low priority and only now, after the rows loaded: posters go first.
        // See `SeriesCache.prefetchBundle`.
        for rail in [continueWatching, nextEpisode, recent] where !rail.isEmpty {
            Task(priority: .utility) {
                await SeriesCache.shared.prefetchBundle(rail, with: model)
            }
        }
        #endif
    }


    // MARK: - Ablage

    /// Whether this state has come from the server yet - until then the libraries
    /// may come from storage and are refreshed alongside.
    private var loadedServer = false

    private func previewShow(_ store: HomeStore, model: AppModel) {
        model.librariesPreOff(store.libraries)
        let disconnected = model.newAccessDisconnected
        continueWatching = store.continueWatching
        nextEpisode = store.nextEpisode
        recent = disconnected ? [] : store.recent
        newMovies = disconnected ? store.newMovies : []
        newSeries = disconnected ? store.newSeries : []
        newAnime = []
        // Only genres that are still chosen, in the chosen order.
        let je = Dictionary(store.genreRails.map { ($0.name, $0.items) },
                            uniquingKeysWith: { a, _ in a })
        genreRails = model.genreChipsShown ? [] : model.startGenres.compactMap { name in
            je[name].map { GenreRail(name: name, items: $0) }
        }
        markLoaded()
    }

    private static var storeFolder: URL? {
        FileManager.default.urls(for: .cachesDirectory, in: .userDomainMask).first?
            .appendingPathComponent("Startseite", isDirectory: true)
    }

    private static func storeRead(_ account: String) async -> HomeStore? {
        guard let folder = storeFolder else { return nil }
        let file = folder.appendingPathComponent(HomeStore.fileName(account: account))
        return await Task.detached(priority: .userInitiated) {
            (try? Data(contentsOf: file)).flatMap(HomeStore.read)
        }.value
    }

    private func storeWrite(_ account: String, model: AppModel) {
        guard let folder = Self.storeFolder else { return }
        let store = HomeStore(
            libraries: model.views, continueWatching: continueWatching,
            nextEpisode: nextEpisode, recent: recent, newMovies: newMovies,
            newSeries: newSeries,
            genreRails: genreRails.map { .init(name: $0.name, items: $0.items) })
        Task.detached(priority: .utility) {
            guard let data = try? store.data() else { return }
            try? FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
            try? data.write(to: folder.appendingPathComponent(HomeStore.fileName(account: account)),
                             options: .atomic)
        }
    }

    /// On sign-out: the state of an account no longer on the device does not
    /// linger.
    static func storeDelete(_ account: String) {
        guard let folder = storeFolder else { return }
        try? FileManager.default.removeItem(
            at: folder.appendingPathComponent(HomeStore.fileName(account: account)))
    }

    /// Back to "nothing loaded yet" - the page shows its placeholders.
    private func wipe() {
        continueWatching = []
        nextEpisode = []
        recent = []
        newMovies = []
        newSeries = []
        newAnime = []
        genreRails = []
        downloadedRail = nil
        libraryRails = []
        smallRow = nil
        reset()
        lastLoaded = nil
        // After an account switch or sign-out this applies again: what comes from
        // storage is refreshed from the server alongside.
        loadedServer = false
    }

    /// Must it be fetched again when returning to the foreground?
    ///
    /// **Not while a run is in flight.** On cold start the phase flips to "active"
    /// while the first run is still waiting - `lastLoaded` is then `nil`, so
    /// everything counted as due, and a second run fetched libraries and all rows
    /// again. Measured in the tvOS simulator: up to five duplicate requests per
    /// launch, the first run discarded. The Mac hangs on the same question
    /// (`didBecomeActiveNotification`).
    var needsRefresh: Bool {
        runningRuns == 0 && Refresh.dueReturn(recent: lastLoaded)
    }

    /// Nothing was ever fetched for this page and no run is in flight: the first load is still owed.
    var firstLoadOwed: Bool { !loaded && runningRuns == 0 }
}

// MARK: - Rust core (`AppModel.coreServes`)
//
// CORE-GAP: `load` above (HomeLoader, HomeStore) still serves tvOS/macOS, whose tile views read `Item`
// images. It goes when those tiles read `RustTileLook` (Plex is a core account now).

#if canImport(SwiftlyCore)
extension HomeModel {
    /// What the tiles of one row show, from the core; `nil` while the old loading feeds the page
    /// (`on` is the switch, so looks left over from an earlier run never reach real titles).
    func rustTileLooks(rail: String, on: Bool) -> [String: RustTileLook]? { on ? rustLooks[rail] : nil }

    /// **"Aus Weiterschauen entfernen".** The core owns the row: it takes the title out and publishes in the same call, the
    /// request and a rollback with its hint are the core's too (`HomeIntent::RemoveFromContinue`). This only reads the row
    /// back into the arrays the view draws, so the call belongs inside the page's change motion. `false` when the core does
    /// not serve this page (the caller then asks the server itself).
    @discardableResult
    func removeFromContinue(_ id: String) -> Bool {
        guard let home = rustFeed?.currentModel else { return false }
        home.removeFromContinue(id)
        adoptRust(home, forAccount)
        return true
    }

    /// **The whole "Aus Weiterschauen entfernen" step, once for iPhone, iPad, Mac and Apple TV.** The row loses the title at
    /// once (the caller wraps this in the page's change motion), the request and a refused removal's rollback with its hint
    /// belong to the core, and the series page's cached main button forgets the position that was just dropped. Only when the
    /// core does not serve this page does the old request run (`AppModel.fromContinueWatchingTake`); the page then catches up
    /// through `watchStateChanged`. No platform edits a list itself.
    func takeOutOfContinue(_ item: Item, model: AppModel) {
        guard removeFromContinue(item.id) else {
            Task { _ = await model.fromContinueWatchingTake(item) }
            return
        }
        SeriesCache.shared.forget(item.seriesId ?? item.id)
        AppLog.writeOut("[Weiterschauen] \(item.seriesName ?? item.name): aus der Reihe genommen (Kern), Anfrage läuft im Hintergrund")
    }

    /// **A refused removal's hint, on every platform.** The core puts the title back and raises the sentence; each platform
    /// shows it in its own strip (iPhone, iPad and Apple TV: `TileRequest`, Mac: `TileMessage`). It was set up by the iOS
    /// home page only, so on Apple TV and the Mac the tile came back without a word.
    private func say(_ text: String) {
        AppLog.writeOut("[Weiterschauen] Kern: Server lehnt ab, Titel zurückgelegt, Hinweis: \(text)")
        #if os(macOS)
        TileMessage.shared.text = text
        #else
        TileRequest.shared.message = text
        #endif
    }

    /// One watcher per core model: a refused removal comes back as a hint (`SwiftlyCore.HomeModel.watchNotices`) with the
    /// rails read again, which the page shows with its change motion. The Task holds neither this page model nor the
    /// core model while it waits to start, and it is cancelled when the core model is replaced and when this page
    /// model goes away (`NoticeWatch`), so no watcher outlives the page.
    ///
    /// **A load the core starts by itself is taken over too** (a delete from the server, another device, the socket
    /// marking the lists stale): the rows followed only this page's own loads before, so a deleted series stayed in
    /// "Nächste Folge" on the Mac until an account switch. While a load of this page runs, that load adopts.
    private func watchNotices(of home: SwiftlyCore.HomeModel) {
        guard watchedHome !== home else { return }
        noticeWatch?.cancel()
        watchedHome = home
        noticeWatch = NoticeWatch(Task { [weak self, weak home] in
            guard let home else { return }
            await home.watchNotices(changed: { [weak self, weak home] in
                guard let self, let home, self.runningRuns == 0, home.status.status == .ready else { return }
                let apply = { self.adoptRust(home, self.forAccount) }
                if let motion = self.rowMotion { motion(apply) } else { apply() }
            }) { [weak self, weak home] text in
                guard let self, let home else { return }
                let apply = { self.adoptRust(home, self.forAccount) }
                if let motion = self.rowMotion { motion(apply) } else { apply() }
                self.say(text)
            }
        })
    }

    /// The wide picture for the head of the TV's home page, from the core: the landscape chain at
    /// `width`, else the page-head chain. `nil` when the core has none (the page then searches on).
    func rustHeroURL(for id: String, width: Int) -> URL? {
        rustFeed?.currentModel?.heroImage(of: id, width: width).flatMap { URL(string: $0.address) }
    }

    /// The load of the home page where the core serves the session (`AppModel.coreServes`): `SwiftlyCore`'s
    /// `HomeModel` stores and shows the preview, fetches, and decides what a row holds. This only moves
    /// its rails into the arrays the view reads and keeps the follow-ups that other screens rely on
    /// (libraries, collections, series prefetch). There is no second path: a core error shows as the
    /// server being out of reach.
    func loadRust(_ model: AppModel) async {
        guard !held else { return }
        guard let session = model.session, let account = AccountRef(session) else { return }
        let itAccount = model.accountSwitch
        runningRuns += 1
        defer { runningRuns -= 1 }
        run += 1
        let myOwn = run
        func applies() -> Bool { myOwn == run && itAccount == model.accountSwitch }
        if itAccount != forAccount, loaded || !allEmpty { wipe() }
        // The tabs for Movies and Series need the libraries. They are asked beside the core's own load, not before it:
        // waiting for them first put one more round trip in front of every row on a cold start.
        let viewsLoad: Task<Void, Never>? = model.views.isEmpty ? Task { await model.loadViews() } : nil
        let feed = rustFeed ?? RustHomeFeed()
        rustFeed = feed
        let prefs = HomePrefs(
            disconnected: model.newAccessDisconnected, genreChips: model.genreChips,
            startGenres: model.startGenres,
            // The two "Next Up" settings (synced, `UserDefaults` like every setting the core also reads).
            nextUpSkipRewatched: UserDefaults.standard.object(forKey: "naechsteWiederschauen") as? Bool != true,
            nextUpMaxDays: (UserDefaults.standard.object(forKey: "naechsteMaxTage") as? NSNumber)?.int64Value,
            // Continue Watching and Next Up as one row (synced, off by default).
            oneRow: UserDefaults.standard.object(forKey: "weiterschauenEineReihe") as? Bool == true)
        guard let home = try? feed.model(for: account, prefs: prefs) else {
            settle(disrupted: true)
            return
        }
        watchNotices(of: home)
        // The library and collection rows and their place among the fixed rows come from the core.
        home.setStartLibraries(model.startLibraries.map {
            HomeLibraryChoice(id: $0.id, name: $0.name, collection: $0.collection)
        })
        home.setRowOrder(model.startOrder.isEmpty ? [] : model.rowOrder)
        model.refreshLibrariesOff()
        // The plain list: the core applies its own rule once it has the libraries. On a cold start they are not here yet,
        // and the effective list would read as "all on" (F-404).
        home.setLibrariesOff(model.librariesOff)
        // Offline the core puts the titles on this device first ("Geladen", B23): finished downloads of this account,
        // newest first, in the server's own format.
        let downloaded = Self.downloadedJSON(model)
        AppLog.writeOut("[Start] Geladen an den Kern beim Laden: \(downloaded.count) von \(model.downloads.entries.count)")
        savedCover = { [weak model] id in model?.downloads.savedCover(for: id) }
        home.setDownloaded(downloaded)
        // **Cold start: the stored rows come with their pictures** (roadmap SP-022). The first adoption of the stored preview
        // waits (at most `warmLimit`) until the pictures of the first screen's rows are in memory, so the first frame shows
        // posters, not placeholders. A server answer in the meantime adopts at once and wins.
        var previewHeld = false
        await home.loadSettled {
            guard applies() else { return }
            if home.status.preview, allEmpty, !previewHeld {
                previewHeld = true
                let pictures = home.launchPictures(perRail: 8).compactMap { URL(string: $0.address) }
                Task { @MainActor in
                    await ImageCache.shared.warm(pictures)
                    if applies() { adoptRust(home, itAccount) }
                }
                return
            }
            adoptRust(home, itAccount)
        }
        await viewsLoad?.value
        guard applies(), !Task.isCancelled else { return }
        adoptRust(home, itAccount)
        adoptLibraryNames(model)
        if home.status.status == .ready {
            lastLoaded = Date()
            loadedServer = true
            // Collections and shares of mixed libraries up front, as `load` does.
            Task { await model.offeringLoad() }
            #if !os(tvOS)
            SeriesCache.shared.prefetch(
                continueWatching + nextEpisode + recent + newSeries + newAnime, with: model)
            #else
            await enrichForHeader(model, home: home, applies: applies)
            #endif
        }
    }

    #if os(tvOS)
    /// An episode's series as the stored header facts know it (stars, age rating, year), for the header until the
    /// series itself is loaded; `nil` when the facts have no entry for it.
    func seriesFacts(for episode: Item) -> Item? {
        guard let id = episode.seriesId, let facts = headerDetails[id] else { return nil }
        return Item(id: id, name: episode.seriesName ?? "", type: "Series").withHeaderFacts(facts)
    }

    /// The header zone of the TV's home page (description, runtime, stars, age rating, remaining time of the
    /// focused title) reads more than a lean tile knows. One request of the core for the ids of every row, once
    /// the rows are up (low priority), puts those single facts on the stand-ins; looks and order stay the core's.
    private func enrichForHeader(_ model: AppModel, home: SwiftlyCore.HomeModel, applies: () -> Bool) async {
        let rows = [continueWatching, nextEpisode, recent, newMovies, newSeries, newAnime] + genreRails.map(\.items)
        let ids = Array(Set(rows.joined().map(\.id)))
        guard !ids.isEmpty else { return }
        let answer = await home.tileDetails(ids: ids)
        guard !answer.isEmpty, applies() else { return }
        let full = Dictionary(answer.map { ($0.id, $0) }, uniquingKeysWith: { first, _ in first })
        factsLines.merge(full.mapValues(\.detailsLine)) { _, new in new }
        headerDetails.merge(full) { _, new in new }
        func upgraded(_ list: [Item]) -> [Item] { list.map { $0.withHeaderFacts(full[$0.id]) } }
        continueWatching = upgraded(continueWatching)
        nextEpisode = upgraded(nextEpisode)
        recent = upgraded(recent)
        newMovies = upgraded(newMovies)
        newSeries = upgraded(newSeries)
        newAnime = upgraded(newAnime)
        genreRails = genreRails.map { GenreRail(name: $0.name, items: upgraded($0.items)) }
        // Where to continue is in these rows; the series page's main button names it at once.
        SeriesCache.shared.nextRemember(from: nextEpisode)
        SeriesCache.shared.nextRemember(from: continueWatching)
        for rail in [continueWatching, nextEpisode, recent] where !rail.isEmpty {
            Task(priority: .utility) {
                await SeriesCache.shared.prefetchBundle(rail, with: model)
            }
        }
    }
    #endif

    /// Moves the core's rails and status into the arrays the view reads.
    ///
    /// Once rows are on screen, the change waits for a free moment (`StartApplyGate`): not inside the player's closing
    /// slide and not while a finger is down, so a tile never moves under a tap.
    private func adoptRust(_ home: SwiftlyCore.HomeModel, _ itAccount: Int) {
        guard loaded, !allEmpty else { adoptRustNow(home, itAccount); return }
        StartApplyGate.shared.run { [weak self] in
            guard let self, itAccount == self.forAccount else { return }
            self.adoptRustNow(home, itAccount)
        }
    }

    private func adoptRustNow(_ home: SwiftlyCore.HomeModel, _ itAccount: Int) {
        let status = home.status
        let rails = RustHomeFeed.rails(of: home)
        // Nothing to show yet: the placeholders stay.
        if status.status == .loading, rails.isEmpty { return }
        var looks: [String: [String: RustTileLook]] = [:]
        var continueWatching: [Item] = []
        var nextEpisode: [Item] = []
        var recent: [Item] = []
        var newMovies: [Item] = []
        var newSeries: [Item] = []
        var newAnime: [Item] = []
        var genreRails: [GenreRail] = []
        var libraries: [Home.LibraryRail] = []
        var smallTitle: String?
        var smallItems: [Item] = []
        var downloaded: GenreRail?
        #if os(tvOS)
        // The facts of the last start, from the core's store, so the header has them in the first frame;
        // the server's answer replaces them in `enrichForHeader`.
        if headerDetails.isEmpty {
            let kept = home.cachedTileDetails()
            headerDetails = Dictionary(kept.map { ($0.id, $0) }, uniquingKeysWith: { first, _ in first })
            factsLines.merge(headerDetails.mapValues(\.detailsLine)) { old, _ in old }
        }
        #endif
        for (rail, tiles) in rails {
            #if os(tvOS)
            let items = tiles.map { Item(rust: $0).withHeaderFacts(headerDetails[$0.id]) }
            #else
            let items = tiles.map(Item.init(rust:))
            #endif
            if let library = HomeRowOrder.library(of: rail.id) {
                libraries.append(Home.LibraryRail(id: library, name: rail.title, items: items))
                looks[rail.id] = Dictionary(
                    tiles.map { ($0.id, RustTileLook($0)) }, uniquingKeysWith: { first, _ in first })
                continue
            }
            looks[rail.id] = Dictionary(
                tiles.map { ($0.id, RustTileLook($0)) }, uniquingKeysWith: { first, _ in first })
            // The small-library row ("Deine Filme/Serien/Mediathek") keeps the core's title.
            if rail.id == "mediathek" {
                // "Deine Mediathek" is no category. A small server's one row is the new
                // additions, called what the big server's rows are called - never the core's "Deine Mediathek".
                smallTitle = String(localized: "Zuletzt hinzugefügt")
                smallItems = items
                continue
            }
            // The core puts it first while offline; the page's configured order does not know it, so it is its own row.
            if rail.id == "downloaded" {
                downloaded = items.isEmpty ? nil : GenreRail(name: rail.title, items: items)
                looks[rail.id] = RustTileLook.saved(looks[rail.id] ?? [:], cover: savedCover)
                continue
            }
            switch rail.kind {
            case .continueWatching: continueWatching = items
            case .nextEpisode: nextEpisode = items
            case .newArrivals: recent = items
            case .newMovies: newMovies = items
            case .newSeries: newSeries = items
            case .newAnime: newAnime = items
            case .genre: genreRails.append(GenreRail(name: rail.title, items: items))
            }
        }
        rustLooks = looks
        self.continueWatching = continueWatching
        self.nextEpisode = nextEpisode
        self.recent = recent
        self.newMovies = newMovies
        self.newSeries = newSeries
        self.newAnime = newAnime
        self.genreRails = genreRails
        self.downloadedRail = downloaded
        self.smallRow = smallTitle.map { SmallRow(title: $0, items: smallItems) }
        libraryRails = libraries
        forAccountLibraries = itAccount
        forAccount = itAccount
        settle(after: status.status, trouble: Trouble(home.loadState))
    }
}
#endif

#if DEBUG
extension HomeModel {
    /// Gate cells and tests: a model standing in `phase` with no rows, which never fetches.
    static func held(_ phase: HomeState) -> HomeModel {
        let page = HomeModel()
        page.phase = phase
        page.held = true
        return page
    }

    /// Snapshot tests only (`Tests/SwiftUIParity`): fills the three rails without a server.
    func seedForSnapshot(continueWatching: [Item], nextEpisode: [Item], recent: [Item]) {
        self.continueWatching = continueWatching
        self.nextEpisode = nextEpisode
        self.recent = recent
        markLoaded()
    }
}
#endif

#if canImport(SwiftlyCore)
/// The Task that listens for the core's hints. Cancels it when the last reference goes: the page model's own `deinit`
/// cannot reach its main-actor state, and a listener that outlives the page would keep the core model alive.
final class NoticeWatch: Sendable {
    private let task: Task<Void, Never>
    init(_ task: Task<Void, Never>) { self.task = task }
    func cancel() { task.cancel() }
    deinit { task.cancel() }
}
#endif

extension HomeModel {
    /// Hands the finished downloads to the page's core model again (they change after the page has loaded).
    func feedDownloaded(_ model: AppModel) {
        guard let home = rustFeed?.currentModel else { return }
        let json = Self.downloadedJSON(model)
        AppLog.writeOut("[Start] Geladen an den Kern: \(json.count)")
        home.setDownloaded(json)
    }

    /// The finished downloads as server JSON, newest first (`HomeModel.setDownloaded`).
    static func downloadedJSON(_ model: AppModel) -> [String] {
        // Every finished download, like the Downloads page (the core keeps the list per signed-in account).
        let encoder = JSONEncoder()
        return model.downloads.entries
            .filter { $0.state == .done }
            .sorted { ($0.recent ?? $0.created) > ($1.recent ?? $1.created) }
            .compactMap { (try? encoder.encode($0.asItem)).flatMap { String(data: $0, encoding: .utf8) } }
    }
}
