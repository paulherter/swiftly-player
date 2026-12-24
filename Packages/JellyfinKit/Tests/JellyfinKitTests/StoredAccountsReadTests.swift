import Foundation
import Testing

@testable import JellyfinKit

/// A keychain that cannot be read right now must never look like "nobody is signed in", and nothing may be written or deleted
/// on the strength of it.
@Suite struct StoredAccountsReadTests {
    private struct Locked: Error {}

    private func session(_ name: String, _ kind: ServerKind = .jellyfin) -> Session {
        Session(accessToken: "t-\(name)", userID: name, userName: name, serverURL: URL(string: "https://\(kind.rawValue).example.com")!, kind: kind)
    }

    private func store(_ kinds: [ServerKind], single: String? = nil) throws -> [String: Data] {
        var out: [String: Data] = [:]
        for kind in kinds { out[kind.bundleStorageKey] = try JSONEncoder().encode(AccountBundle(session("\(kind.rawValue)-user", kind))) }
        if let single { out["session"] = try JSONEncoder().encode(session(single)) }
        return out
    }

    @Test func aFailedReadIsAnErrorAndNotAnEmptyList() throws {
        let entries = try store([.jellyfin, .emby], single: "alt")
        for locked in [ServerKind.jellyfin.bundleStorageKey, ServerKind.emby.bundleStorageKey, ServerBundles.pointerKey] {
            #expect(throws: Locked.self) {
                try ServerBundles.stored(singleSession: "session") { key in
                    if key == locked { throw Locked() }
                    return entries[key]
                }
            }
        }
    }

    @Test func aFailedReadOfTheSingleSessionIsAnErrorToo() throws {
        #expect(throws: Locked.self) {
            try ServerBundles.stored(singleSession: "session") { if $0 == "session" { throw Locked() } else { return nil } }
        }
    }

    @Test func theSingleSessionIsAdoptedOnlyWithoutAJellyfinBundle() throws {
        let old = try store([.emby], single: "alt")
        let adopted = ServerBundles.stored(singleSession: "session") { old[$0] }
        #expect(adopted.adopted && adopted.bundles.bundle(for: .jellyfin)?.activeOne.userName == "alt")
        #expect(adopted.bundles.activeKind == .emby, "the kind in use stays")

        let new = try store([.jellyfin], single: "alt")
        let kept = ServerBundles.stored(singleSession: "session") { new[$0] }
        #expect(!kept.adopted && kept.bundles.active?.activeOne.userName == "jellyfin-user")
    }

    @Test func nothingStoredIsNobodySignedIn() {
        let none = ServerBundles.stored(singleSession: "session") { _ in nil }
        #expect(!none.adopted && none.bundles.kinds.isEmpty)
    }

    /// "Sie ist noch da" is only true for a device that had an account at the last successful read.
    @Test func onlyADeviceThatHadAnAccountMaySayItIsStillThere() throws {
        let name = "StoredAccountsNote.\(UUID().uuidString)"
        let defaults = try #require(UserDefaults(suiteName: name))
        defer { defaults.removePersistentDomain(forName: name) }
        #expect(!StoredAccountsNote.known(in: defaults), "never signed in")

        let entries = try store([.plex])
        StoredAccountsNote.remember(ServerBundles.stored(singleSession: "session") { entries[$0] }.bundles, in: defaults)
        #expect(StoredAccountsNote.known(in: defaults))

        StoredAccountsNote.remember(ServerBundles.stored(singleSession: "session") { _ in nil }.bundles, in: defaults)
        #expect(!StoredAccountsNote.known(in: defaults), "signed out again")
    }
}
