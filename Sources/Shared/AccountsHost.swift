import Foundation
import JellyfinKit
import SwiftlyCore

/// A failure of the core with its sentence already readable (`readableError` shows `errorDescription`).
struct AccountFailure: LocalizedError {
    let text: String
    /// The server has Quick Connect switched off: a page that also has name and password goes there.
    var quickConnectOff = false
    var errorDescription: String? { text }
}

/// **Where accounts are made and kept: the core's `AccountsModel`.**
///
/// Sign-in with name and password (Jellyfin, Emby), Quick Connect (code, wait, sign-in), the Plex sign-in,
/// switching, removing and the new address of a Plex server all run in the core, which saves the
/// accounts under the very Keychain entries `ServerBundles` always used (`konten`, `konten.emby`,
/// `konten.plex`, `aktiveArt`; `AccountsParityTests`). The app reads the saved state back with
/// `ServerBundles.load` and builds its `Session`s from it, so old and new builds share the data.
///
/// This file imports `SwiftlyCore` and `JellyfinKit` side by side; the names both have (`ServerKind`)
/// are written with their module.
@MainActor
final class AccountsHost {
    static let shared = AccountsHost()

    private var model: AccountsModel?
    /// The round over old Seerr passwords ran in this launch.
    private var clearingSeerr = false
    /// The core's server and sign-in calls; one object, because it remembers the server it checked.
    private var login: LegacyLogin?

    private init() {}

    /// The core's model. Swift still writes the bundle in two places (the debug test session) and the
    /// core keeps its own copy, so every call starts by reading what is stored.
    /// The single session of the time before multiple accounts: the core does not read it, so it goes into
    /// the Jellyfin bundle first (what `AppModel.loadBundles` adopts in memory); the old entry stays.
    private static func adoptSingleSession() {
        // Only when every entry could be read: this write replaces all bundles, so an unreadable one would be lost.
        guard let (stored, adopted) = try? ServerBundles.stored(singleSession: "session", read: { try Keychain.find(key: $0) }),
            adopted else { return }
        try? stored.save { key, data in
            if let data { try Keychain.save(data, key: key) } else { Keychain.delete(key: key) }
        }
    }

    /// The key of the account the core stored last and made active (what `done` carries back).
    var activeAccountKey: String? { (try? fresh())?.accounts().first(where: \.active)?.key }
    /// The address the active account is saved under.
    var activeAccountAddress: String? { (try? fresh())?.accounts().first(where: \.active)?.serverUrl }
    /// The active account's user name (Quick Connect: the server picks the user, not the page).
    var activeAccountName: String? { (try? fresh())?.accounts().first(where: \.active)?.userName }
    /// The active account's own picture on its server (no token needed for a user's picture; Plex has none here).
    var activeAccountImage: URL? {
        guard let a = (try? fresh())?.accounts().first(where: \.active), a.kind != .plex, let base = URL(string: a.serverUrl) else { return nil }
        return ImageAddress(base: base, token: nil, kind: a.kind == .emby ? .emby : .jellyfin).user(a.userId, border: AppModel.userImageEdge)
    }

    /// An account signed in while the Keychain was locked joins the stored ones (F-15). The app reads the bundles itself, so it asks
    /// for this first; without such an account nothing happens.
    func adoptWaiting() {
        let waits = model != nil || JellyfinKit.ServerKind.allCases.contains { Self.waiting(key: $0.bundleStorageKey) != nil }
        if waits { _ = try? fresh() }
    }

    /// The accounts signed in while the entry `key` could not be read: the core keeps them next to it (`waiting_key` in
    /// swiftly-accounts/src/store.rs). `nil` when there are none or they cannot be read either.
    static func waiting(key: String) -> Data? {
        ["\(key).neu", "\(key).neu.2", "\(key).neu.3", "\(key).neu.4"].lazy.compactMap { Keychain.load(key: $0) }.first
    }

    /// Once per device, a moment after the launch: the Seerr passwords stored under names of nobody signed in
    /// here go (the core's rule, which keeps everything while names or accounts cannot be read). Later launches do nothing.
    func clearStraySeerrPasswords() {
        guard !clearingSeerr else { return }
        clearingSeerr = true
        Task {
            try? await Task.sleep(for: .seconds(3))
            if model == nil { model = try? AppCore.shared.accounts() }
            guard let model else { return }
            Task.detached(priority: .utility) { _ = model.clearStraySeerrPasswords(names: KeychainSeerrNames()) }
        }
    }

    /// Every launch, also with nobody signed in, a moment after it: what an earlier version left, or a sign-out the app did not live
    /// to finish. Call it only once the accounts were read; the core keeps everything too while they cannot be.
    func keepSeerrAnswersAfterLaunch() {
        Task {
            try? await Task.sleep(for: .seconds(3))
            if model == nil { model = try? AppCore.shared.accounts() }
            guard let model else { return }
            Task.detached(priority: .utility) { _ = model.keepSeerrAnswers(names: KeychainSeerrNames()) }
        }
    }

    /// What Seerr answered to somebody who signed out goes, everybody else's stays (the core's rule). Call it once the account and
    /// its Seerr session have left the Keychain.
    func keepSeerrAnswers() {
        guard let model = try? fresh() else { return }
        Task.detached(priority: .utility) { _ = model.keepSeerrAnswers(names: KeychainSeerrNames()) }
    }

    private func fresh() throws -> AccountsModel {
        Self.adoptSingleSession()
        let m: AccountsModel
        if let model { m = model } else {
            do { m = try AppCore.shared.accounts() } catch { throw Self.failure(error) }
            model = m
        }
        m.reload()
        return m
    }

    /// u7-1b (UNBUILT, no xcodebuild): the core's one-time notice when saved accounts could not be read, naming the
    /// server ("Dein Konto bei Emby konnte nicht gelesen werden."), nil when all could be read.
    /// The profile list shows it with one row per server (`signInRows()`).
    func unreadableNotice() -> String? { try? fresh().unreadableNotice() }

    /// Every server that needs a new sign-in, one row each with its own address and second line (F-52).
    func signInRows() -> [SwiftlyCore.SignInRowInfo] { (try? fresh().signInRows(elsewhere: [])) ?? [] }

    /// The server refused an account the app has signed out: that server is listed as needing a new sign-in, with the address
    /// it had. The other accounts of its kind stay.
    func noteRefused(kind: JellyfinKit.ServerKind, address: String, userName: String) {
        try? fresh().noteRefused(kind: Self.coreKind(kind), serverUrl: address, userName: userName)
    }

    /// The sign-in a row opened is done: the row goes, also when the server has another address by now.
    func forgetSignIn(kind: SwiftlyCore.ServerKind, address: String) {
        try? fresh().forgetSignIn(kind: kind, serverUrl: address)
    }

    /// u7-5: where this kind was signed in before, so its sign-in form opens with the address filled in; nil when unknown.
    func signInURL(for kind: SwiftlyCore.ServerKind) -> URL? { (try? fresh())?.signInURL(for: kind) }

    /// The core's address check (`checkServer`): who answers at `address`. An Engine also answers the old public info as
    /// "Jellyfin Server 10.x", so kind, name and version are taken from here, never from that answer.
    /// It also says where the server answers from now (`moved`).
    func check(address: URL, kind: JellyfinKit.ServerKind = .jellyfin) async -> SwiftlyCore.ServerCheck? {
        guard let m = try? fresh() else { return nil }
        return try? await m.checkServer(address: address.absoluteString, kind: Self.coreKind(kind))
    }

    #if DEBUG
    /// `-SwiftlyEngineSignIn`: the core's address check and sign-in with the kind the check found (no UI).
    func debugCheck(address: URL) async throws -> SwiftlyCore.ServerCheck {
        try await fresh().checkServer(address: address.absoluteString, kind: .jellyfin)
    }
    func debugSignIn(address: URL, kind: SwiftlyCore.ServerKind, user: String, password: String) async throws {
        let m = try fresh()
        NetworkMemory.shared.clear()
        do { _ = try await m.signIn(address: address.absoluteString, kind: kind, user: user, password: password) }
        catch { throw Self.failure(error, in: m, at: address) }
    }

    /// `-SwiftlyLiveRevoked <kind> <address>`: marks that kind as refused through the core's own `markRevoked`.
    func debugMarkRevoked(arguments: [String]) {
        guard let i = arguments.firstIndex(of: "-SwiftlyLiveRevoked"), i + 2 < arguments.count,
            let kind = ["jellyfin": SwiftlyCore.ServerKind.jellyfin, "emby": .emby, "plex": .plex][arguments[i + 1]]
        else { return }
        try? fresh().markRevoked(kind: kind, serverUrl: arguments[i + 2], userName: "demo")
        AppLog.writeOut("[Livelauf] markRevoked(\(arguments[i + 1]), \(arguments[i + 2])) done")
    }
    #endif

    /// The core's sentence; for a network code it has no sentence for, the system's text (the old
    /// `readableError` on Apple), from the failures the HTTP client saw.
    private static func failure(_ error: any Error, in model: AccountsModel? = nil, at address: URL? = nil) -> any Error {
        guard case CoreError.Failed(let message) = error else { return error }
        guard let model else { return AccountFailure(text: message) }
        return AccountFailure(text: NetworkMemory.shared.sentence(message, host: address?.host) {
            model.failureTextSystem(message: message, code: $0, systemText: $1)
        })
    }

    private static func coreKind(_ kind: JellyfinKit.ServerKind) -> SwiftlyCore.ServerKind {
        switch kind {
        case .jellyfin: .jellyfin
        case .emby: .emby
        case .plex: .plex
        }
    }

    // MARK: Password

    /// Signs in at `address` and saves the account (it becomes the one in use). `from`: the check before it, when it was led there
    /// from another address; the core may then save the account under that one (`savedAddress`).
    @discardableResult
    func signIn(address: URL, kind: JellyfinKit.ServerKind, user: String, password: String,
                from: SwiftlyCore.SignInFrom? = nil) async throws -> SwiftlyCore.SignedIn {
        let m = try fresh()
        NetworkMemory.shared.clear()
        let signed: SwiftlyCore.SignedIn
        do {
            signed = try await m.signIn(
                address: address.absoluteString, kind: Self.coreKind(kind), user: user, password: password, from: from)
        } catch { throw Self.failure(error, in: m, at: address) }
        keepHeaders(signed, asked: address, from: from, in: m)
        // Seerr signs in with this account without asking: the password goes to the Keychain, nowhere else.
        if kind != .plex {
            let server = Session.serverIdentity(of: signed.savedAddress(asked: address))
            KeychainSeerrPassword(server: server, user: user).remember(password: password)
            SeerrCore.moveRetry(server: server, user: user, core: AppCore.shared.raw)
        }
        return signed
    }

    /// The own headers belong to the address the account is saved under.
    private func keepHeaders(_ signed: SwiftlyCore.SignedIn, asked: URL, from: SwiftlyCore.SignInFrom?, in m: AccountsModel) {
        for (headers, address) in signed.headersToStore(asked: asked, from: from, accounts: m.accounts().map(\.serverUrl)) {
            AppModel.ownHeadersKeep(headers, for: address)
        }
    }

    // MARK: Quick Connect

    func quickStart(address: URL) async throws -> LoginCode {
        let m = try fresh()
        NetworkMemory.shared.clear()
        let answer: SwiftlyCore.QuickConnectStart
        do {
            answer = try await m.quickConnectBegin(address: address.absoluteString)
        } catch { throw Self.failure(error, in: m, at: address) }
        switch answer {
        case .code(let code): return LoginCode(code: code.code, confidential: code.confidential)
        case .switchedOff(let text): throw AccountFailure(text: text, quickConnectOff: true)
        }
    }

    /// How a wait for approval ended.
    enum QuickOutcome {
        /// Approved: the core signed in and saved the account.
        case approved
        /// Ran out or failed: the closing sentence.
        case ended(String)
        /// The caller stopped it.
        case stopped
    }

    private final class Rest: QuickConnectListener {
        private let handler: @Sendable (Int64) -> Void
        init(_ handler: @escaping @Sendable (Int64) -> Void) { self.handler = handler }
        func rest(seconds: Int64) { handler(seconds) }
    }

    /// Waits for the approval of `code`; `rest` hears the seconds left once a second. `from` as in `signIn`.
    func quickWait(address: URL, code: LoginCode, from: SwiftlyCore.SignInFrom? = nil,
                   rest: @escaping @Sendable (Int64) -> Void) async throws -> QuickOutcome
    {
        let m = try fresh()
        NetworkMemory.shared.clear()
        do {
            let end = try await m.quickConnectWait(
                address: address.absoluteString,
                code: QuickCode(code: code.code, confidential: code.confidential), listener: Rest(rest), from: from)
            if let signed = end.signedIn {
                keepHeaders(signed, asked: address, from: from, in: m)
                return .approved
            }
            if let message = end.message { return .ended(message) }
            return .stopped
        } catch is CancellationError {
            return .stopped
        } catch { throw Self.failure(error, in: m, at: address) }
    }

    // MARK: Server check (Emby)

    /// What the core's `embyCheck` found at an address.
    struct EmbyCheck: Decodable {
        struct Account: Decodable { let id: String; let name: String; let image: String? }
        let result: String
        let name: String
        let version: String
        let adresse: String
        let konten: [Account]
        let found: String?
        let message: String?
        let frage: String?
        let detail: String?
        let erlauben: String?
        let ablehnen: String?
        let host: String?
        let fehler: String?
        /// The server answered from another address; `adresse` is the one to go on with.
        let moved: ServerMoved?

        /// The `InsecureServer` question when `result == "insecure"`.
        var insecureAsk: InsecureAsk? {
            guard result == "insecure", let frage, let detail, let erlauben, let ablehnen else { return nil }
            return InsecureAsk(unsicher: true, adresse: adresse, host: host ?? "", frage: frage, detail: detail,
                               erlauben: erlauben, ablehnen: ablehnen, fehler: fehler ?? "")
        }
    }

    /// Checks `raw` as an Emby server (scheme guess, fallback, "looks like Jellyfin", the accounts of its sign-in
    /// page). The custom headers are put down in the app's table by the caller: the HTTP client reads that one.
    func embyCheck(_ raw: String) async -> EmbyCheck? {
        guard let m = try? fresh() else { return nil }
        let text = await legacy(m).embyCheck(address: raw, headers: "[]")
        return try? JSONDecoder().decode(EmbyCheck.self, from: Data(text.utf8))
    }

    /// The core's server calls for the network search (a plain object the search loop uses off the main actor).
    func legacyForSearch() throws -> LegacyLogin { legacy(try fresh()) }

    private func legacy(_ m: AccountsModel) -> LegacyLogin {
        if let login { return login }
        let l = m.legacyLogin()
        login = l
        return l
    }

    // MARK: Server check (Jellyfin)

    /// The server the core found at an address (the scheme it answered on included).
    struct Linked: Decodable {
        let name: String
        let version: String
        /// The address to go on with: the new one when the server has moved under the same name.
        let adresse: String
        let moved: ServerMoved?
    }

    /// Checks `raw` as a Jellyfin server: the scheme guess and, only for an address typed without
    /// one, the other scheme. Throws the core's sentence of the **first** attempt.
    func linkUp(_ raw: String) async throws -> Linked {
        let m = try fresh()
        NetworkMemory.shared.clear()
        let text: String
        do { text = try await legacy(m).linkUp(address: raw, headers: "[]") } catch { throw Self.failure(error, in: m) }
        // https did not answer on a server outside the local network: the core asks first (nothing went over http).
        if let ask = InsecureAsk.read(text) { throw ask }
        do { return try JSONDecoder().decode(Linked.self, from: Data(text.utf8)) } catch { throw Self.failure(error, in: m) }
    }

    /// The same check for a server that is being ADDED: the running session stays as it is (the core holds
    /// the server for the sign-in that follows). Throws ``InsecureAsk`` like ``linkUp(_:)``.
    func onboardingConnect(_ raw: String) async throws -> Linked {
        let m = try fresh()
        NetworkMemory.shared.clear()
        let text: String
        do { text = try await legacy(m).onboardingConnect(address: raw, headers: "[]") } catch { throw Self.failure(error, in: m) }
        if let ask = InsecureAsk.read(text) { throw ask }
        do { return try JSONDecoder().decode(Linked.self, from: Data(text.utf8)) } catch { throw Self.failure(error, in: m) }
    }

    /// The answer to the core's `InsecureServer` question; the core remembers it for that server on this device.
    func insecureAnswer(address: String, allow: Bool) {
        guard let m = try? fresh() else { return }
        legacy(m).insecureAnswer(address: address, allow: allow)
    }

    // MARK: Who is watching, Quick Connect offer

    /// The public users of the server at `address` and the image address of each (empty when the
    /// server does not give the list).
    func publicUsers(address: URL) async -> (users: [PublicUser], images: [String: URL]) {
        guard let m = try? fresh() else { return ([], [:]) }
        let l = legacy(m)
        l.onboardingRemember(address: address.absoluteString, emby: false)
        let text = await l.publicUser(newServer: true)
        struct Row: Decodable { let kennung: String; let name: String; let bild: String? }
        guard let rows = try? JSONDecoder().decode([Row].self, from: Data(text.utf8)) else { return ([], [:]) }
        var users: [PublicUser] = []
        var images: [String: URL] = [:]
        for row in rows {
            let json = Data(#"{"Id":\#(Self.quoted(row.kennung)),"Name":\#(Self.quoted(row.name))}"#.utf8)
            if let u = try? JSONDecoder().decode(PublicUser.self, from: json) { users.append(u) }
            if let bild = row.bild, let url = URL(string: bild) { images[row.kennung] = url }
        }
        return (users, images)
    }

    private static func quoted(_ s: String) -> String {
        (try? String(data: JSONEncoder().encode(s), encoding: .utf8)) ?? "\"\""
    }

    /// Whether the Jellyfin server at `address` has Quick Connect switched on.
    func quickConnectOffered(address: URL) async -> Bool {
        guard let m = try? fresh() else { return false }
        let l = legacy(m)
        l.onboardingRemember(address: address.absoluteString, emby: false)
        return await l.quickConnectOffered(newServer: true)
    }

    // MARK: Switch, remove

    /// Is the saved account `key` an administrator of its server (`Policy.IsAdministrator`)? `nil` when the server did not
    /// answer, so the caller asks again later instead of remembering a "no".
    func isAdministrator(key: String) async -> Bool? {
        guard let m = try? fresh(), let info = try? await m.accountDefaults(key: key), info.answered else { return nil }
        return info.isAdministrator
    }

    /// Makes the saved account `key` the one in use. The sentence for the user when it could not be saved: then the account
    /// before is still the one in use.
    @discardableResult
    func switchTo(key: String) -> String? {
        do { _ = try fresh().switchTo(key: key) } catch { return Self.sentence(error, else: String(localized: "Das hat nicht geklappt.")) }
        return nil
    }

    /// Removes the saved account `key` (and what the core cached for it). The sentence for the user when that failed.
    @discardableResult
    func remove(key: String) -> String? {
        do { _ = try fresh().remove(key: key) } catch { return Self.sentence(error, else: String(localized: "Das hat nicht geklappt.")) }
        return nil
    }

    /// Whether the saved account `key` is the last one of its server, so what is kept for the server as a whole goes with it. The
    /// core's answer, asked before the account goes; there is no second rule here.
    func isLastOfServer(key: String) -> Bool { (try? fresh())?.isLastOfServer(key: key) ?? false }

    /// Signs the account out for real: gone locally at once, the server told afterwards. The sentence for the user when it
    /// could not be saved: then the account is still signed in, here and at the server.
    @discardableResult
    func removeAndSignOff(key: String) -> String? {
        do { _ = try fresh().removeAndSignOffLater(key: key) } catch { return Self.sentence(error, else: String(localized: "Das hat nicht geklappt.")) }
        return nil
    }

    /// The core's own sentence, else `other`.
    private static func sentence(_ error: any Error, else other: String) -> String {
        if case CoreError.Failed(let message) = error { return message }
        return other
    }

    // MARK: Plex

    /// The Plex sign-in of this installation: same identity the Swift `PlexIdentity.thisDevice` made.
    func plexSignIn() throws -> PlexSignIn {
        let m = try fresh()
        #if os(iOS)
        let platform = "iOS"
        #elseif os(tvOS)
        let platform = "tvOS"
        #else
        let platform = "macOS"
        #endif
        return m.plexSignIn(
            clientId: AppModel.deviceID, appVersion: VersionNumber.outBundle, platform: platform,
            device: platform, deviceName: AppModel.deviceName)
    }

    /// The Plex client asks for another address (the network changed, a request did not get through):
    /// plex.tv's list, every address probed, the best that answers. Same answer as
    /// `PlexClient.standardResolver`, from the core.
    static func plexRoute(_ details: PlexSessionDetails) async throws -> PlexResolvedRoute {
        let route: PlexRouteInfo?
        // One log line with the time of the whole search (plex.tv's list and every probe): the first Plex load of a
        // session waits for it, and nothing else showed where the seconds went.
        let began = Date()
        do {
            route = try await shared.plexSignIn().bestRoute(
                accountToken: details.accountToken, machineIdentifier: details.machineIdentifier, remembered: nil)
        } catch {
            AppLog.writeOut("[Plex] Adresssuche fehlgeschlagen nach \(Int(Date().timeIntervalSince(began) * 1000)) ms")
            throw failure(error)
        }
        AppLog.writeOut("[Plex] Adresssuche \(Int(Date().timeIntervalSince(began) * 1000)) ms · "
            + (route.map { "\($0.isLocal ? "lokal" : $0.isRelay ? "Relay" : "extern")" } ?? "keine Antwort"))
        guard let route, let uri = URL(string: route.uri) else { throw PlexError.serverUnreachable }
        return PlexResolvedRoute(
            connection: PlexChosenConnection(
                machineIdentifier: details.machineIdentifier, uri: uri, isLocal: route.isLocal,
                isRelay: route.isRelay),
            token: route.token)
    }

    /// The resolver the Plex client gets (`MediaServerFactory`).
    nonisolated static let plexResolver: PlexClient.Resolver = { details in
        try await AccountsHost.plexRoute(details)
    }

    /// Lets a request of the Plex client out, once the core knows where the server is asked (`SharedRoute`: the same rule and
    /// the same search as the core's own pages). Never lets one out because the core could not be asked.
    nonisolated static let plexGate: PlexClient.Gate = { session in
        guard let way = await AppCore.shared.plexRoute(session) else { throw JellyfinError.network(code: -1004) }
        let found: PlexRouteInfo?
        do { found = try await way.settle() } catch {
            try Task.checkCancellation()
            throw JellyfinError.network(code: "\(error)".contains("-1001") ? -1001 : -1004)
        }
        guard let found else { return nil }
        guard let uri = URL(string: found.uri) else { throw JellyfinError.network(code: -1004) }
        return PlexResolvedRoute(
            connection: PlexChosenConnection(
                machineIdentifier: session.plex?.machineIdentifier ?? "", uri: uri, isLocal: found.isLocal,
                isRelay: found.isRelay),
            token: found.token)
    }

    /// A Plex client moved to another address: keeps it in the saved account.
    func plexMoved(key: String, address: URL, token: String, local: Bool, relay: Bool) {
        guard let m = try? fresh() else { return }
        _ = m.movePlexRoute(
            key: key, route: PlexRouteInfo(uri: address.absoluteString, isLocal: local, isRelay: relay, token: token))
    }
}

/// Hears the seconds left of the Plex code.
final class PlexRest: PlexPinListener {
    private let handler: @Sendable (Int64) -> Void
    init(_ handler: @escaping @Sendable (Int64) -> Void) { self.handler = handler }
    func rest(seconds: Int64) { handler(seconds) }
}

/// **A typed server address, as the core reads it.**
///
/// The app never guesses a scheme and never decides whether a host is on the home network.
/// These are the core's answers, as `URL`s.
enum TypedAddress {
    /// The addresses a check of `raw` may try, in order: the one the core starts on, then (only for an address
    /// typed without a scheme) the other scheme. The app needs both for its header table; whether the second is
    /// ever tried is the core's decision. Empty for unreadable input.
    static func candidates(_ raw: String) -> [URL] {
        SwiftlyCore.typedServerAddresses(raw: raw).compactMap { URL(string: $0) }
    }

    /// The address the core starts on, `nil` for unreadable input.
    static func first(_ raw: String) -> URL? { candidates(raw).first }

    /// Is `raw` a readable Seerr address?
    static func seerrIsReadable(_ raw: String) -> Bool { !SwiftlyCore.typedSeerrAddresses(raw: raw).isEmpty }
}
