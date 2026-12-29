import Foundation
import JellyfinKit
import Observation
import SwiftUI
import SwiftlyCore

/// The library page a Seerr tile stands for, when the own server has it.
enum SeerrOwn: Hashable {
    case title(Item)
    case person(Person)
    case collection(Item)
}

extension AppModel {
    /// Finds the library item of a Seerr tile by its TMDB id (`nil` when the server has none, or is not a
    /// Jellyfin/Emby one: Plex has no id lookup, so its tiles stay Seerr tiles).
    func ownTarget(for card: SeerrCard) async -> SeerrOwn? {
        guard let client = client as? JellyfinClient else { return nil }
        let kind: String
        switch card.art {
        case "person": kind = "Person"
        case "collection": kind = "BoxSet"
        case "tv": kind = "Series"
        default: kind = "Movie"
        }
        guard let id = try? await client.itemID(tmdb: Int(card.tmdb), kind: kind, title: card.title),
              let item = try? await client.item(id: id) else { return nil }
        switch card.art {
        case "person": return .person(Person(id: item.id, name: item.name, type: "Actor"))
        case "collection": return .collection(item)
        default: return .title(item)
        }
    }
}

/// **Search and discover over Seerr, as the Search page draws them.**
///
/// One object for the page: the empty page's rails and the merged search block. The core decides what is
/// shown (groups, words, the "nothing at Seerr" line, offline); this file keeps the records, resolves which
/// tile the own library has (so it opens its normal page) and never decides a word itself.
/// While Seerr is not connected nothing is loaded and `ready` stays false: the page draws no Seerr part.
/// An answer that knows the word it was made for; it is only handed out for that same word.
struct SearchAnswer<Value> {
    private var word = ""
    private var stored: Value?

    mutating func store(_ value: Value, for word: String) {
        self.word = word
        stored = value
    }

    mutating func clear() { stored = nil; word = "" }

    func value(for current: String) -> Value? {
        guard !current.isEmpty, word == current else { return nil }
        return stored
    }
}

extension SeerrModel {
    /// Reads the discover rails once (the core stashes them), so Search shows them at once on its first visit.
    func warmDiscover() {
        let hub = hub
        Task { _ = try? await SwiftlyCore.SeerrListsScreen(hub: hub).loadDiscover() }
    }
}

@MainActor
@Observable
final class SeerrSearchFlow {
    @ObservationIgnored private let model: AppModel
    @ObservationIgnored private var lists: SwiftlyCore.SeerrListsScreen
    @ObservationIgnored private var listsHub: SwiftlyCore.SeerrHub
    /// The word the page wants answered now. Observed: a new word hides the old answer at once.
    private var current = ""

    /// Seerr is connected and its session works.
    private(set) var ready = false
    /// Connected, but the server does not answer at all (no session to read yet).
    private(set) var unreachable = false
    private(set) var rails: SwiftlyCore.SeerrDiscoverRails?
    /// There are rails to draw. **They stay when Seerr fails afterwards**: its session or a later read may be gone for a
    /// moment, what stands on the page is still true.
    var railsStand: Bool { model.seerr.connected && rails?.load == .content }
    /// Seerr's genres (films and series merged by the core) for the idle page; empty until read, or when Seerr gives none.
    private(set) var genres: [SwiftlyCore.SeerrGenre] = []
    private var answer = SearchAnswer<SwiftlyCore.SeerrSearchInfo>()
    /// The answer for the current word only; the answer of an earlier word is never shown for a new one.
    var found: SwiftlyCore.SeerrSearchInfo? { answer.value(for: current) }
    /// The library pages of tiles (by `SeerrCard.id`) that the own server has.
    private(set) var own: [String: SeerrOwn] = [:]

    init(model: AppModel) {
        self.model = model
        listsHub = model.seerr.hub
        lists = SwiftlyCore.SeerrListsScreen(hub: listsHub)
    }

    /// A different connection (account or Seerr switch) starts everything again.
    private func renew() {
        guard listsHub !== model.seerr.hub else { return }
        listsHub = model.seerr.hub
        lists = SwiftlyCore.SeerrListsScreen(hub: listsHub)
        ready = false
        unreachable = false
        rails = nil
        genres = []
        answer.clear()
        own = [:]
        current = ""
    }

    /// Asks the hub; false and nothing else without a connection.
    @discardableResult
    func prepare() async -> Bool {
        await model.seerr.start.wait()
        renew()
        guard model.seerr.connected else {
            ready = false
            unreachable = false
            return false
        }
        ready = await listsHub.ready()
        unreachable = !ready && listsHub.info().state == .offline
        return ready
    }

    // MARK: Discover

    /// The idle page's genres (the core merges films and series by name). Own call, so the rails never wait for it.
    func loadGenres() async {
        guard await prepare() else { return }
        let screen = lists
        guard let named = try? await screen.loadGenres(), screen === lists else { return }
        genres = named
    }

    func loadDiscover() async {
        // The rails of the last visit are there at once (the core's stash); the live read below replaces them.
        renew()
        if rails == nil, model.seerr.connected, let stale = try? await lists.restoreDiscover() {
            rails = stale
            ready = true
            // The rails of the last visit open their library pages too: a tap before the live read must not reach
            // Seerr's request page for a film the server has.
            await resolve(Self.titles(stale))
        }
        guard await prepare() else { return }
        let screen = lists
        guard let loaded = try? await screen.loadDiscover(), screen === lists else { return }
        let next = Self.standing(rails, loaded)
        guard next == loaded else { return }
        rails = loaded
        // A title the library has only in part (some seasons) opens the library's page too: the season chooser
        // there requests the rest. Every film and series is asked, not only those Seerr marks as on the server:
        // Seerr learns about the library only on its own sync, so a title can stand on the server unmarked.
        await resolve(Self.titles(loaded))
    }

    /// What the page shows after a read: a read that failed never takes the place of rails that stand.
    nonisolated static func standing(_ old: SwiftlyCore.SeerrDiscoverRails?,
                                     _ loaded: SwiftlyCore.SeerrDiscoverRails) -> SwiftlyCore.SeerrDiscoverRails {
        guard let old, old.load == .content else { return loaded }
        switch loaded.load {
        case .content, .empty: return loaded
        case .idle, .loading, .offline, .failed: return old
        }
    }

    /// The film and series tiles of the rails, the ones that can have a library page.
    private static func titles(_ rails: SwiftlyCore.SeerrDiscoverRails) -> [SeerrCard] {
        rails.rails.flatMap(\.tiles).filter { $0.art == "movie" || $0.art == "tv" }
    }

    // MARK: Search

    /// Searches `term` (empty resets). The caller has waited out the typing pause.
    func search(_ term: String) async {
        current = term
        guard !term.isEmpty else {
            answer.clear()
            return
        }
        guard await prepare() || unreachable else {
            answer.clear()
            return
        }
        guard ready else { return }
        let screen = lists
        guard let info = try? await screen.search(term: term), term == current, screen === lists else { return }
        answer.store(info, for: term)
        // Persons and collections open the library's own page; without one they have nowhere to go.
        await resolve(info.groups.filter { $0.kind == .people || $0.kind == .collections }.flatMap(\.tiles))
    }

    /// The page typed a new word: whatever answered an older word is gone from the page at once, before the
    /// typing pause is over.
    func expect(_ term: String) {
        current = term
    }

    func reset() {
        current = ""
        answer.clear()
    }

    // MARK: What a Search page draws (one answer for every platform)

    /// Titles from Seerr that the own server does not have. The core already drops the ones Seerr says are
    /// available; a title the library search found by the same TMDB id (`known`) does not appear twice either.
    func tiles(known: Set<String>) -> [SeerrCard] {
        guard ready, let found, found.load == .content else { return [] }
        return found.groups
            .filter { $0.kind == .movies || $0.kind == .series }
            .flatMap(\.tiles)
            .filter { !known.contains(String($0.tmdb)) }
    }

    /// People of the Seerr search that the own library has (they open the person's page).
    var ownPeople: [(card: SeerrCard, person: Person)] {
        guard ready, let found else { return [] }
        return found.groups.filter { $0.kind == .people }.flatMap(\.tiles).compactMap { card in
            if case .person(let person)? = own[card.id] { return (card, person) }
            return nil
        }
    }

    /// Collections of the Seerr search that the own library has.
    var ownCollections: [Item] {
        guard ready, let found else { return [] }
        return found.groups.filter { $0.kind == .collections }.flatMap(\.tiles).compactMap { card in
            if case .collection(let item)? = own[card.id] { return item }
            return nil
        }
    }

    /// The page has something from Seerr to draw: tiles, a person or a collection the library has.
    func shows(known: Set<String>) -> Bool {
        !tiles(known: known).isEmpty || !ownPeople.isEmpty || !ownCollections.isEmpty
    }

    /// Seerr is connected but did not answer: one calm box, not an empty block.
    var offline: Bool { unreachable || (ready && found?.load == .offline) }

    func groupTitle(_ kind: SwiftlyCore.SearchGroupKind) -> String {
        found?.groups.first { $0.kind == kind }?.title ?? ""
    }

    /// The core's "Auch nicht bei Seerr." line, only when Seerr really answered with nothing.
    var nothingLine: String? {
        guard ready, found?.load == .empty else { return nil }
        return found?.nothingLine
    }

    /// The tiles the own library has, looked up side by side.
    private func resolve(_ cards: [SeerrCard]) async {
        let todo = cards.filter { own[$0.id] == nil }
        guard !todo.isEmpty else { return }
        let model = model
        // Every tile, six questions at a time (the rails hold far more than the first 24, and a tile left out opens
        // Seerr's page even when the server has the title).
        let results = await withTaskGroup(of: (String, SeerrOwn?).self) { group in
            var waiting = todo[...]
            for card in waiting.prefix(6) { group.addTask { (card.id, await model.ownTarget(for: card)) } }
            waiting = waiting.dropFirst(6)
            var done: [String: SeerrOwn] = [:]
            for await (id, target) in group {
                if let target { done[id] = target }
                if let next = waiting.first {
                    waiting = waiting.dropFirst()
                    group.addTask { (next.id, await model.ownTarget(for: next)) }
                }
            }
            return done
        }
        guard !results.isEmpty else { return }
        withAnimation(Theme.reveal) { own.merge(results) { $1 } }
    }
}
