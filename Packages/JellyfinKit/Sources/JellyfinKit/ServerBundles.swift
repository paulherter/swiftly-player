import Foundation

/// **One bundle of accounts per kind of server, and which kind is current.**
///
/// The Jellyfin bundle is the `AccountBundle` that was always stored as `konten`, byte for
/// byte. Emby and Plex get their own (`konten.emby`, `konten.plex`) instead of sharing
/// one list, so that an older app version that only knows `konten` never meets an
/// account it would treat as Jellyfin. This type only holds and (de)serializes them;
/// where the bytes go (keychain on Apple, file elsewhere) is decided by the caller through
/// the closures of ``load(read:)`` and ``save(write:)``.
public struct ServerBundles: Sendable, Equatable {

    /// Where the pointer to the current kind is kept.
    public static let pointerKey = "aktiveArt"

    public private(set) var bundles: [ServerKind: AccountBundle]
    public private(set) var activeKind: ServerKind

    public init(bundles: [ServerKind: AccountBundle] = [:], activeKind: ServerKind = .jellyfin) {
        self.bundles = bundles
        self.activeKind = bundles[activeKind] != nil ? activeKind : Self.firstKind(in: bundles) ?? activeKind
    }

    /// The bundle of the current kind, if the user is signed in with it.
    public var active: AccountBundle? { bundles[activeKind] }

    public func bundle(for kind: ServerKind) -> AccountBundle? { bundles[kind] }

    /// Kinds that have accounts, in the fixed order of ``ServerKind``.
    public var kinds: [ServerKind] { ServerKind.allCases.filter { bundles[$0] != nil } }

    /// Replaces (or with `nil` removes) the bundle of one kind. If the current kind loses
    /// its bundle, another kind with accounts takes over.
    public mutating func set(_ bundle: AccountBundle?, for kind: ServerKind) {
        bundles[kind] = bundle
        if bundles[activeKind] == nil, let other = Self.firstKind(in: bundles) { activeKind = other }
    }

    /// Makes a kind current; ignored when it has no bundle.
    public mutating func switchTo(_ kind: ServerKind) {
        if bundles[kind] != nil { activeKind = kind }
    }

    private static func firstKind(in bundles: [ServerKind: AccountBundle]) -> ServerKind? {
        ServerKind.allCases.first { bundles[$0] != nil }
    }

    // MARK: Storage

    /// - Parameter read: returns the stored bytes for a key, or `nil` if there are none.
    ///   An entry that cannot be decoded counts as missing.
    public static func load(read: (String) throws -> Data?) rethrows -> ServerBundles {
        var found: [ServerKind: AccountBundle] = [:]
        for kind in ServerKind.allCases {
            if let data = try read(kind.bundleStorageKey),
               let bundle = try? JSONDecoder().decode(AccountBundle.self, from: data) {
                found[kind] = bundle
            }
        }
        let pointer = try read(pointerKey)
            .flatMap { String(data: $0, encoding: .utf8) }
            .flatMap(ServerKind.init(rawValue:))
        return ServerBundles(bundles: found, activeKind: pointer ?? .jellyfin)
    }

    /// The stored accounts as an app start reads them: every kind, plus the single session of the time before multiple accounts,
    /// which belongs into an empty Jellyfin bundle. `adopted` says that it came from there.
    ///
    /// **A read that fails is no missing entry.** `read` returns `nil` only when there is none and throws when the store cannot be
    /// read (a locked keychain); the error goes on to the caller, so "could not read" never looks like "nobody is signed in" and
    /// nothing is written or deleted on the strength of it.
    public static func stored(singleSession: String, read: (String) throws -> Data?) rethrows -> (bundles: ServerBundles, adopted: Bool) {
        var found = try load(read: read)
        guard found.bundle(for: .jellyfin) == nil,
              let old = AccountBundle.outStore(bundle: nil, individual: try read(singleSession)) else { return (found, false) }
        let active = found.activeKind
        found.set(old, for: .jellyfin)
        // A kind that was current stays so; otherwise the adopted one is.
        if found.bundle(for: active) != nil { found.switchTo(active) }
        return (found, true)
    }

    /// Writes every kind (`nil` data removes the entry) and the pointer.
    public func save(write: (String, Data?) throws -> Void) throws {
        for kind in ServerKind.allCases {
            try write(kind.bundleStorageKey, try bundles[kind].map { try JSONEncoder().encode($0) })
        }
        try write(Self.pointerKey, bundles.isEmpty ? nil : Data(activeKind.rawValue.utf8))
    }
}

/// **Whether this device had an account the last time the key store could be read.** A key store that cannot be read does not say
/// whether there is one, so a page may only claim "it is still there" on the strength of this note. The note says yes or no,
/// never who or where. Without a note (a new install, an update, the settings not readable either) the answer is no.
public enum StoredAccountsNote {
    static let key = "accounts.stored"

    /// Call after every successful read of the stored accounts.
    public static func remember(_ read: ServerBundles, in defaults: UserDefaults = .standard) {
        let any = !read.kinds.isEmpty
        if defaults.object(forKey: key) as? Bool != any { defaults.set(any, forKey: key) }
    }

    public static func known(in defaults: UserDefaults = .standard) -> Bool { defaults.bool(forKey: key) }
}
