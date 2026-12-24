#if os(macOS)
import Foundation
import Security
import Testing

@testable import SwiftlyCore

/// "Could not read" is never "nothing is there": the core would take it for an app that never had this entry and write over it.
@Suite("Keychain that cannot be read")
struct KeychainUnreadableTests {
    private func store(_ answer: @escaping @Sendable (Bool) -> OSStatus?) -> KeychainSecretStore {
        KeychainSecretStore(service: "swiftly.unreadable", dataProtection: true, gate: SecretGate(refusing: answer))
    }

    @Test func aLockedOldKeychainIsNotAnEmptyOne() {
        let secrets = store { old in old ? errSecInteractionNotAllowed : nil }
        #expect(throws: SecretError.self) { try secrets.get(name: "konten") }
    }

    /// Its other errors say that this Mac has no such store.
    @Test func anOldKeychainThatIsNotThereIsEmpty() throws {
        let secrets = store { old in old ? errSecNoSuchKeychain : nil }
        #expect(try secrets.get(name: "konten") == nil)
    }

    @Test func successWithoutBytesIsNotAnEmptyKeychain() {
        let secrets = store { old in old ? nil : errSecSuccess }
        #expect(throws: SecretError.self) { try secrets.get(name: "konten") }
    }
}
#endif
