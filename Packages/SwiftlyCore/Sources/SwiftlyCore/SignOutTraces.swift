import Foundation
import JellyfinKit

/// An account on its way out. Names and addresses, no secret: it is noted in the settings until the sign-out is finished.
public struct LeavingAccount: Codable, Equatable, Sendable {
    /// `Session.accountKey`.
    public let key: String
    public let server: URL
    /// `Session.serverIdentity` and `Session.serverSuffix`: the names of what is kept per server.
    public let identity: String
    public let suffix: String
    public let user: String

    public init(_ session: JellyfinKit.Session) {
        key = session.accountKey
        server = session.serverURL
        identity = session.serverIdentity
        suffix = session.serverSuffix
        user = session.userName
    }
}

/// **What goes with an account that signs out on this device.** At once: its Seerr session (what the core cached for it goes with
/// the account itself, `AccountsModel`). With the last account of a server also the own headers, everything of Seerr and the
/// pictures of that server. The headers go only after the server has answered, because the sign-out itself needs them to get
/// through; an app that ends before finishes at the next launch.
///
/// Whether an account is the last one of its server is the core's answer, given before the account goes
/// (`AccountsModel.isLastOfServer`). Not for an account the server refused: "sign in again" needs the headers.
@MainActor
public struct SignOutTraces {
    /// Who is still signed in, or waits for a new sign-in, by the address of the server.
    public struct Staying: Sendable {
        public var accounts: [JellyfinKit.Session]
        /// Refused accounts; empty text when nobody knows where it was.
        public var refused: [String]
        public init(accounts: [JellyfinKit.Session], refused: [String]) {
            self.accounts = accounts
            self.refused = refused
        }
    }

    /// The accounts whose sign-out is not finished, by their key.
    static let unfinishedKey = "abmeldenOffen"

    private let defaults: UserDefaults
    private let secrets: KeychainSecretStore
    private let names: KeychainSeerrNames
    private let protected: ProtectedSettings
    private let cookies: any SeerrCookieJar
    private let start: StartPictures
    /// `nil` while the stored accounts cannot be read.
    private let staying: () -> Staying?
    /// Reads the stored headers when this launch could not yet, forgets those of the server and stores the rest. `false`: not now.
    private let forgetHeaders: (_ server: URL, _ others: [URL]) -> Bool
    private let forgetPictures: (_ server: URL, _ others: [URL]) -> Void

    public init(staying: @escaping () -> Staying?, forgetHeaders: @escaping (URL, [URL]) -> Bool,
                forgetPictures: @escaping (URL, [URL]) -> Void) {
        let service = ProofIsolation.keychainService()
        self.init(defaults: .standard, secrets: KeychainSecretStore(service: service), names: KeychainSeerrNames(service: service),
                  protected: .shared, cookies: HTTPCookieSeerrJar(), start: StartPictures(), staying: staying, forgetHeaders: forgetHeaders,
                  forgetPictures: forgetPictures)
    }

    init(defaults: UserDefaults, secrets: KeychainSecretStore, names: KeychainSeerrNames, protected: ProtectedSettings,
         cookies: any SeerrCookieJar, start: StartPictures, staying: @escaping () -> Staying?, forgetHeaders: @escaping (URL, [URL]) -> Bool,
         forgetPictures: @escaping (URL, [URL]) -> Void) {
        self.defaults = defaults
        self.secrets = secrets
        self.names = names
        self.protected = protected
        self.cookies = cookies
        self.start = start
        self.staying = staying
        self.forgetHeaders = forgetHeaders
        self.forgetPictures = forgetPictures
    }

    // MARK: The three steps

    /// Before the last account of a server goes: from here on the sign-out will be finished, if need be at the next launch.
    public func begin(_ leaving: LeavingAccount) { change { $0[leaving.key] = leaving } }

    /// The account stays after all, or nothing is left to do.
    public func end(_ leaving: LeavingAccount) { change { $0[leaving.key] = nil } }

    /// What goes at once. **Only when the account is not the one in front any more**: the settings sync would take the entries
    /// that go for a change of its user and tell the other devices.
    public func clearSeerr(_ leaving: LeavingAccount, last: Bool) {
        var slots = [seerrSessionSlot(server: leaving.identity, user: leaving.user),
                     seerrPasswordSlot(server: leaving.identity, user: leaving.user)]
        var settings = [seerrSessionTimeSlot(server: leaving.identity, user: leaving.user),
                        // The core's `own_account_slot`.
                        "seerrOwnAccount|\(leaving.identity)|" + leaving.user.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()]
        if last {
            let server = "seerr|" + leaving.identity
            slots += (names.names() ?? []).filter { $0 == server || $0.hasPrefix(server + "|") }
            let own = defaults.dictionaryRepresentation().keys.filter { Self.isSeerr($0, of: leaving) }
            let secret = (protected.keys() ?? []).filter { Self.isSeerr($0, of: leaving) }
            settings += own
            for key in secret { protected.set(nil, key) }
            // The server's copy still has them, with the time these accounts know already. The minus sign tells the settings sync
            // to take that copy after a new sign-in all the same (the core's `forget_seerr`).
            for account in Set([leaving.key] + (own + secret).compactMap(Self.parkedFor)) {
                let key = Self.serverTimeKey(account)
                if let time = defaults.object(forKey: key) as? Double, time > 0 { defaults.set(-time, forKey: key) }
            }
        }
        for slot in Set(slots) {
            if let session = try? secrets.get(name: slot), let access = try? JSONDecoder().decode(SeerrAccess.self, from: Data(session.utf8)) {
                cookies.forget(address: access.address.absoluteString)
            }
            try? secrets.remove(name: slot)
        }
        for key in settings where !ProtectedSettings.holds(key) { defaults.removeObject(forKey: key) }
    }

    /// The rest, after the server's answer or at the next launch. `headersSeen`: `OwnHeaders.changes` at the sign-out. Did
    /// somebody set headers since, a sign-in is under way, and the next launch decides.
    public func finish(_ leaving: LeavingAccount, headersSeen: Int) {
        guard let staying = staying() else { return }
        guard !Self.somebody(staying, on: leaving) else { end(leaving); return }
        // A refused account nobody knows the server of: it may be this one.
        guard !staying.refused.contains(where: \.isEmpty) else { return }
        // Once more: an answer that was on its way may have come after the first time.
        clearSeerr(leaving, last: true)
        guard OwnHeaders.changes == headersSeen else { return }
        let others = staying.accounts.map(\.serverURL) + staying.refused.compactMap(URL.init(string:))
        guard forgetHeaders(leaving.server, others) else { return }
        forgetPictures(leaving.server, others)
        end(leaving)
    }

    /// At the launch, once the accounts are read: finishes what the last one did not get to.
    public func finishAll() {
        for leaving in unfinished.values { finish(leaving, headersSeen: OwnHeaders.changes) }
    }

    /// The pictures of Start for the launch picker, at once and whatever the server says. `signedIn`: who is left on this device.
    public func clearStart(signedIn: [JellyfinKit.Session]) { start.forget(signedIn: signedIn) }

    // MARK: Parts

    /// Somebody signed in there again (or waits to) before the sign-out was finished. Only that: who was the last one is the
    /// core's answer from before.
    private static func somebody(_ staying: Staying, on leaving: LeavingAccount) -> Bool {
        staying.accounts.contains { $0.serverIdentity == leaving.identity || written($0.serverURL.absoluteString) == written(leaving.server.absoluteString) }
            || staying.refused.contains { written($0) == written(leaving.server.absoluteString) }
    }

    /// An address or the server part of a settings name, however it is written.
    private static func written(_ text: some StringProtocol) -> String {
        var text = text.lowercased()
        while text.hasSuffix("/") { text.removeLast() }
        return text
    }

    /// Whether the setting `key` belongs to Seerr (or the music server beside it) on the server of `leaving`.
    private static func isSeerr(_ key: String, of leaving: LeavingAccount) -> Bool {
        let parts = key.split(separator: "|", omittingEmptySubsequences: false)
        guard parts.count >= 2, !parts[1].isEmpty else { return false }
        if ["seerrSyncZeit", "seerrOwnAccount"].contains(parts[0]) { return parts[1] == leaving.identity }
        var name = String(parts[0])
        for ending in ["Parked", "Kept"] where name.hasSuffix(ending) { name.removeLast(ending.count); break }
        return ["seerrServer", "seerrModus", "droppedneedleServer"].contains(name)
            && written(parts[1]) == written(leaving.suffix.drop(while: { $0 == "|" }))
    }

    /// The account whose setting is put aside under `key` (`seerrModusParked|<server>|<account key>`).
    private static func parkedFor(_ key: String) -> String? {
        let parts = key.split(separator: "|", maxSplits: 2, omittingEmptySubsequences: false)
        return parts.count == 3 && parts[0].hasSuffix("Parked") ? String(parts[2]) : nil
    }

    /// Where the settings sync keeps the server's time `account` last agreed on (milliseconds).
    nonisolated public static func serverTimeKey(_ account: String) -> String { "einstellungenSyncServer|" + account }

    var unfinished: [String: LeavingAccount] {
        defaults.data(forKey: Self.unfinishedKey).flatMap { try? JSONDecoder().decode([String: LeavingAccount].self, from: $0) } ?? [:]
    }

    private func change(_ change: (inout [String: LeavingAccount]) -> Void) {
        var all = unfinished
        change(&all)
        if !all.isEmpty, let data = try? JSONEncoder().encode(all) {
            defaults.set(data, forKey: Self.unfinishedKey)
        } else {
            defaults.removeObject(forKey: Self.unfinishedKey)
        }
    }
}
