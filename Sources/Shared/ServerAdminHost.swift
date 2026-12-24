import Foundation
import JellyfinKit
import Observation
import SwiftlyCore

/// **Who may open the server page.** A Jellyfin administrator (`Policy.IsAdministrator`, read by the core); everyone else
/// gets no row. The answer is kept per account for the run, so Profile has the row in its first frame on every visit
/// after the first (`warm` asks while the libraries load).
@MainActor
final class ServerAdminAccess {
    static let shared = ServerAdminAccess()

    private let answers = InFlightAnswers<Bool>()

    private init() {}

    /// The remembered answer, or `nil` before the first one.
    func cached(_ session: Session?) -> Bool? {
        guard let session else { return nil }
        return answers.cached(session.accountKey)
    }

    /// Asks once per account; a second caller waits for the running question. A missing answer (offline) is not remembered.
    @discardableResult
    func resolve(_ session: Session?) async -> Bool {
        guard let session, session.kind == .jellyfin else { return false }
        // Asked of the session's own account, like Android does (`Core.isAdministrator`): the saved-account list does not
        // hold a session that was not saved (the fixture runs), which answered "no answer" and hid the Server section.
        return await answers.answer(session.accountKey) {
            guard let account = AppCore.shared.account(session) else { return nil }
            return try? await AppCore.shared.raw.isAdministrator(account: account)
        } ?? false
    }

    /// Forgets the answers (sign-out).
    func forget() { answers.forget() }
}

/// **The one Profile entry for requests, reports and the server**, as the core decides it (`SeerrHub.profileEntry`):
/// "Verwaltung" for an administrator, "Meine Anfragen" for everyone else with Seerr, nothing without either. Keeps
/// the last answer so the row is there in the first frame on a later visit.
@MainActor
@Observable
final class ManagementEntryFlow {
    private var scoped = AccountScoped<SwiftlyCore.ProfileEntry>()
    /// The fresh answer for the current account; never another account's.
    var entry: SwiftlyCore.ProfileEntry? { scoped.value }
    /// The first load has finished (entry or none), so a page can stop reserving room for the row.
    private(set) var answered = false
    /// The last answer per account, kept for the app's lifetime so a later visit has the entry in its first frame.
    private static var remembered: [String: SwiftlyCore.ProfileEntry] = [:]

    /// What the page shows: the fresh answer, else the one this account got last time.
    func shown(_ session: Session?) -> SwiftlyCore.ProfileEntry? {
        scoped.value(for: session?.accountKey) ?? session.flatMap { Self.remembered[$0.accountKey] ?? Self.stored($0.accountKey) }
    }

    /// The answer of an earlier run, so the very first visit of a session already knows (no late pop-in). Only what the
    /// row shows is kept; the sections come with the fresh answer. An account that got no entry stores nothing.
    private static func defaultsKey(_ account: String) -> String { "profile.managementEntry." + account }

    private static func stored(_ account: String) -> SwiftlyCore.ProfileEntry? {
        guard let raw = UserDefaults.standard.dictionary(forKey: defaultsKey(account)),
              let kind = raw["kind"] as? String, let title = raw["title"] as? String else { return nil }
        return SwiftlyCore.ProfileEntry(kind: kind == "admin" ? .admin : .mine, title: title,
                                        under: raw["under"] as? String, count: (raw["count"] as? Int64) ?? 0, sections: [])
    }

    private static func store(_ entry: SwiftlyCore.ProfileEntry?, _ account: String) {
        guard let entry else { UserDefaults.standard.removeObject(forKey: defaultsKey(account)); return }
        var raw: [String: Any] = ["kind": entry.kind == .admin ? "admin" : "mine", "title": entry.title, "count": entry.count]
        if let under = entry.under { raw["under"] = under }
        UserDefaults.standard.set(raw, forKey: defaultsKey(account))
    }

    func load(_ model: AppModel) async {
        let key = model.session?.accountKey
        scoped.reset(ifNot: key)
        defer { answered = true }
        let administrator = await ServerAdminAccess.shared.resolve(model.session)
            || (ServerAdminAccess.shared.cached(model.session) ?? false)
        guard let account = AppCore.shared.account(model.session) else {
            if let key, scoped.store(nil, for: key, current: model.session?.accountKey) { Self.remembered[key] = nil; Self.store(nil, key) }
            return
        }
        await model.seerr.start.wait()
        let hub = model.seerr.hub
        if await SeerrConnectionLists.ready(model, hub: hub) { _ = try? await hub.refreshCounts() }
        let next = hub.profileEntry(serverKind: account.serverKind, isAdministrator: administrator)
        // The account may have changed while the answers were on their way: that result is not for the new account.
        guard let key, scoped.store(next, for: key, current: model.session?.accountKey) else { return }
        Self.remembered[key] = next
        Self.store(next, key)
    }

    /// Keeps the row's number current while the page is on screen (after ``load``).
    func follow(_ model: AppModel) async {
        guard let key = model.session?.accountKey else { return }
        await Self.changes(model) { next in
            guard self.scoped.store(next, for: key, current: model.session?.accountKey) else { return }
            Self.remembered[key] = next
            Self.store(next, key)
        }
    }

    /// Hands over the core's entry now and after every change of its counts or rights (a verdict, a withdrawal, a new
    /// request), until the task is cancelled or the account or the connection is another one.
    static func changes(_ model: AppModel, _ apply: (SwiftlyCore.ProfileEntry) -> Void) async {
        guard let account = AppCore.shared.account(model.session) else { return }
        let key = model.session?.accountKey
        let administrator = await ServerAdminAccess.shared.resolve(model.session)
        await model.seerr.start.wait()
        let hub = model.seerr.hub
        while !Task.isCancelled, model.session?.accountKey == key, hub === model.seerr.hub {
            // Version first, entry second: a change between the two is not missed.
            let seen = hub.version()
            // A connection that is not signed in would take the Seerr sections away: what stands stays.
            if hub.available(), let next = hub.profileEntry(serverKind: account.serverKind, isAdministrator: administrator) {
                apply(next)
            }
            guard (try? await hub.changed(seen: seen)) != nil else { return }
        }
    }
}

/// What the page behind the entry needs, as a route value (the core's entry is not `Hashable`).
struct ManagementHubRoute: Hashable {
    struct Section: Hashable {
        /// "requests", "issues", "server".
        let kind: String
        let title: String
        let count: Int
        let manage: Bool
    }

    let title: String
    let sections: [Section]

    init(_ entry: SwiftlyCore.ProfileEntry) {
        title = entry.title
        sections = entry.sections.map {
            Section(kind: "\($0.kind)", title: $0.title, count: Int($0.count), manage: $0.manage)
        }
    }
}

/// **Whether a hub already has its sections**: a route from the stored row has none yet (the row appears before the core
/// answered), so the hub asks itself, shows its platform's spinner meanwhile and goes back when there is no entry.
/// One piece for iPhone, Mac and TV.
enum ManagementHubResolution {
    case loading
    case ready(ManagementHubRoute)

    init(_ route: ManagementHubRoute) { self = route.sections.isEmpty ? .loading : .ready(route) }

    var isLoading: Bool { if case .loading = self { return true } else { return false } }

    /// The route to draw: the resolved one, else the one the hub was opened with.
    func route(fallback: ManagementHubRoute) -> ManagementHubRoute {
        if case .ready(let ready) = self { return ready }
        return fallback
    }

    /// Asks the core for the entry; `nil` when there is none any more (signed out, rights gone).
    @MainActor
    static func load(_ model: AppModel) async -> ManagementHubRoute? {
        let flow = ManagementEntryFlow()
        await flow.load(model)
        return flow.entry.map(ManagementHubRoute.init)
    }
}
