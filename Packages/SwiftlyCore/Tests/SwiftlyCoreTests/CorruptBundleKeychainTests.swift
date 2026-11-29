import Foundation
import Security
import Testing

@testable import SwiftlyCore

/// u7-1 on Apple, through the real `KeychainSecretStore` (the memory gate: a hostless test bundle has no Keychain
/// entitlement, `SecItemAdd` answers errSecMissingEntitlement): one account bundle holds junk bytes, the others are
/// fine. The core must keep the junk item (set aside, not deleted) and every other account must survive a save.
/// The real simulator Keychain is covered by the `-SwiftlyTestCorruptBundle` proof run (`CorruptBundleHook`).
@Suite("Corrupt account bundle in the real Keychain (u7-1)", .serialized)
struct CorruptBundleKeychainTests {
    private let jellyfin =
        #"{"konten":[{"accessToken":"t","userID":"1","userName":"paul","serverURL":"https://jellyfin.example.com"},"#
        + #"{"accessToken":"u","userID":"2","userName":"eltern","serverURL":"https://jellyfin.example.com"}],"aktiveKennung":"2"}"#

    private func store(_ gate: SecretGate, _ service: String) -> KeychainSecretStore {
        KeychainSecretStore(service: service, dataProtection: false, gate: gate)
    }

    private func model(_ store: KeychainSecretStore) throws -> AccountsModel {
        let core = Core(platform: FakePlatform(), secrets: store, store: MemoryKeyValue(), http: testHttp())
        return try core.accountsModel(deviceId: "test-device", locale: "de")
    }

    private func raw(_ gate: SecretGate, _ service: String, _ key: String) -> Data? {
        let request: [String: Any] = [
            kSecClass as String: kSecClassGenericPassword, kSecAttrService as String: service, kSecAttrAccount as String: key,
            kSecReturnData as String: true, kSecMatchLimit as String: kSecMatchLimitOne,
        ]
        var found: CFTypeRef?
        return gate.copyMatching(request as CFDictionary, &found) == errSecSuccess ? found as? Data : nil
    }

    private static let junk: [(String, Data)] = [
        ("text", Data("setup-e garbage".utf8)),
        ("not-utf8", Data([0xFF, 0xFE, 0x00, 0xC3, 0x28, 0xA0, 0xA1])),
        ("wrong-shape", Data(#"{"konten":"nope"}"#.utf8)),
    ]

    @Test(arguments: junk)
    func junkBundleIsKeptAndOtherAccountsSurviveASave(_ junk: (String, Data)) throws {
        let service = "swiftly.corrupt.\(UUID().uuidString)"
        let gate = SecretGate(memoryOnly: true)
        let secrets = store(gate, service)
        try secrets.set(name: "konten", value: jellyfin)
        try secrets.set(name: "aktiveArt", value: "jellyfin")
        #expect(secrets.save(junk.1, "konten.emby") == errSecSuccess)

        let accounts = try model(secrets)
        let list = accounts.accounts()
        #expect(list.map(\.userName) == ["paul", "eltern"], "the readable accounts are listed")
        #expect(accounts.needsSignIn().contains(.emby), "the damaged kind needs a new sign-in")
        #expect(accounts.unreadableNotice() != nil, "the core says so")

        // Two saves: switch account, then remove one; each rewrites every bundle.
        _ = accounts.switchTo(key: try #require(list.first).key)
        _ = accounts.remove(key: try #require(list.last).key)

        #expect(raw(gate, service, "konten.emby") == junk.1, "the damaged item is untouched after a save")
        let remaining = try #require(raw(gate, service, "konten").flatMap { String(data: $0, encoding: .utf8) })
        #expect(remaining.contains("paul") && !remaining.contains("eltern"), "only the removed account is gone")
    }

    #if DEBUG
    @Test func hookCorruptsOnlyInADebugProofRunForAKnownAccount() throws {
        let gate = SecretGate(memoryOnly: true)
        let secrets = store(gate, "swiftly.hook.\(UUID().uuidString)")
        let proof = ["Swiftly", "-SwiftlyFixture", "http://127.0.0.1:1"]
        #expect(CorruptBundleHook.apply(arguments: proof + ["-SwiftlyTestCorruptBundle", "konten.emby"], store: secrets) == "konten.emby")
        #expect(try secrets.get(name: "konten.emby") == CorruptBundleHook.junk)
        #expect(CorruptBundleHook.apply(arguments: ["Swiftly", "-SwiftlyTestCorruptBundle", "konten"], store: secrets) == nil,
                "not a proof run: the real service would be hit")
        #expect(CorruptBundleHook.apply(arguments: proof + ["-SwiftlyTestCorruptBundle", "konten"], store: secrets, debugBuild: false) == nil,
                "a release build never corrupts")
        #expect(CorruptBundleHook.apply(arguments: proof + ["-SwiftlyTestCorruptBundle", "session"], store: secrets) == nil,
                "only the three bundle names")
        #expect(try secrets.get(name: "konten") == nil && (try secrets.get(name: "session")) == nil)
    }
    #endif
}
