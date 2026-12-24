import Foundation
import Security
import Testing

@testable import SwiftlyCore

/// The Seerr passwords earlier versions kept under names of nobody signed in here, over a Keychain in memory; the system's is
/// never asked. The rule itself is tested in the core (`crates/swiftly-seerr/tests/it/stray_tests.rs`).
@Suite("Stray Seerr passwords")
struct StraySeerrPasswordsTests {
    private static let server = "https://jellyfin.example.com"
    private let service = "swiftly.stray.\(UUID().uuidString)"
    private let own = seerrPasswordSlot(server: Self.server, user: "Paula")
    private let stray = seerrPasswordSlot(server: Self.server, user: "somebody")
    private let session = seerrSessionSlot(server: Self.server, user: "somebody")
    private let accounts =
        #"{"konten":[{"accessToken":"t","userID":"1","userName":"Paula","serverURL":"https://jellyfin.example.com"}],"aktiveKennung":"1"}"#

    private func store(_ gate: SecretGate, service: String? = nil) -> KeychainSecretStore {
        KeychainSecretStore(service: service ?? self.service, dataProtection: false, gate: gate)
    }

    private func model(_ secrets: any SecretStore) throws -> AccountsModel {
        try Core(platform: FakePlatform(), secrets: secrets, store: MemoryKeyValue(), http: testHttp())
            .accountsModel(deviceId: "test-device", locale: "de")
    }

    private func names(_ gate: SecretGate) -> KeychainSeerrNames {
        KeychainSeerrNames(service: service, dataProtection: false, gate: gate)
    }

    private func filled(_ gate: SecretGate, accounts: String?) throws -> KeychainSecretStore {
        let secrets = store(gate)
        if let accounts { try secrets.set(name: "konten", value: accounts) }
        for name in [own, stray, session] { try secrets.set(name: name, value: "x") }
        return secrets
    }

    @Test func onlyTheStrangersPasswordGoes() throws {
        let gate = SecretGate(memoryOnly: true)
        let secrets = try filled(gate, accounts: accounts)
        let other = store(gate, service: "swiftly.stray.other")
        try other.set(name: stray, value: "not ours")

        #expect(Set(try #require(names(gate).names())) == [own, stray, session], "no other service, nothing without the prefix")
        #expect(try model(secrets).clearStraySeerrPasswords(names: names(gate)))
        #expect(try secrets.get(name: stray) == nil)
        for name in [own, session] { #expect(try secrets.get(name: name) == "x") }
        #expect(try secrets.get(name: "konten") != nil)
        #expect(try other.get(name: stray) == "not ours")
    }

    @Test func withoutAnAccountNothingGoes() throws {
        let gate = SecretGate(memoryOnly: true)
        let secrets = try filled(gate, accounts: nil)
        #expect(try !model(secrets).clearStraySeerrPasswords(names: names(gate)))
        #expect(try secrets.get(name: stray) == "x")
    }

    /// The names can be listed, the accounts cannot be read.
    @Test func withLockedAccountsNothingGoes() throws {
        final class Locked: SecretStore, @unchecked Sendable {
            let inner: KeychainSecretStore
            init(_ inner: KeychainSecretStore) { self.inner = inner }
            func get(name: String) throws -> String? {
                if name.hasPrefix("konten") { throw SecretError.Unreadable(detail: "locked") }
                return try inner.get(name: name)
            }
            func set(name: String, value: String) throws { try inner.set(name: name, value: value) }
            func remove(name: String) throws { try inner.remove(name: name) }
        }
        let gate = SecretGate(memoryOnly: true)
        let secrets = try filled(gate, accounts: accounts)
        #expect(try !model(Locked(secrets)).clearStraySeerrPasswords(names: names(gate)))
        #expect(try secrets.get(name: stray) == "x")
    }

    /// A Keychain that does not answer has no list, not an empty one: the device is not done, the next launch clears.
    @Test func aLockedKeychainHasNoList() throws {
        let locked = SecretGate(refusing: { _ in errSecInteractionNotAllowed })
        #expect(names(locked).names() == nil)
        let gate = SecretGate(memoryOnly: true)
        let secrets = try filled(gate, accounts: accounts)
        let accountsModel = try model(secrets)
        #expect(!accountsModel.clearStraySeerrPasswords(names: names(locked)))
        #expect(try secrets.get(name: stray) == "x")
        #expect(accountsModel.clearStraySeerrPasswords(names: names(gate)))
        #expect(try secrets.get(name: stray) == nil)
    }
}
