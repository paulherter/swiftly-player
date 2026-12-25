import Foundation
import Security
import Testing

@testable import SwiftlyCore

/// Where Seerr is, with the headers of its gateway: in the Keychain. The one here lives in memory, the system's is never asked.
@Suite("Protected settings", .serialized)
struct ProtectedSettingsTests {
    private static let key = "seerrServer|https://media.example.com"
    private static let old = Data(#"{"address":"https://seerr.example.com","headers":[{"name":"X-Gate","value":"made-up"}]}"#.utf8)
    private static let new = Data(#"{"address":"https://new.example.com"}"#.utf8)
    private let service = "swiftly.protected"

    private func store(_ defaults: UserDefaults, _ gate: SecretGate) -> ProtectedSettings {
        ProtectedSettings(defaults: defaults, service: service, dataProtection: false, gate: gate)
    }

    private func kept(_ gate: SecretGate, _ key: String = key) throws -> Data? {
        try KeychainSecretStore(service: service, dataProtection: false, gate: gate).get(name: key).map { Data($0.utf8) }
    }

    @Test func onlyWhereSeerrIsBelongsHere() {
        for key in ["seerrServer", "seerrServer|a", "seerrServerParked|a|a|b", "seerrServerKept|a", "droppedneedleServer|a"] {
            #expect(ProtectedSettings.holds(key), "\(key)")
        }
        for key in ["seerrModus|a", "seerrSyncZeit|a|b", "startReihen", "seerrServerX", "", "|seerrServer"] {
            #expect(!ProtectedSettings.holds(key), "\(key)")
        }
    }

    @Test func anOldValueMovesOverWithoutLoss() throws {
        let defaults = TestDefaults.make(for: Self.self)
        defer { TestDefaults.remove(for: Self.self) }
        let gate = SecretGate(memoryOnly: true)
        let other = "droppedneedleServer|https://other.example.com"
        defaults.set(Self.old, forKey: Self.key)
        defaults.set(Self.new, forKey: other)
        defaults.set("auto", forKey: "seerrModus|https://media.example.com")
        store(defaults, gate).moveOld()
        #expect(defaults.object(forKey: Self.key) == nil)
        #expect(defaults.object(forKey: other) == nil)
        #expect(defaults.string(forKey: "seerrModus|https://media.example.com") == "auto")
        // The next launch.
        let again = store(defaults, gate)
        #expect(again.data(Self.key) == Self.old)
        #expect(again.data(other) == Self.new)
        #expect(again.keys() == [other, Self.key])
    }

    @Test func aLockedKeychainLosesNothing() throws {
        let defaults = TestDefaults.make(for: Self.self)
        defer { TestDefaults.remove(for: Self.self) }
        let door = Door()
        let gate = SecretGate(refusing: { _ in door.shut ? errSecInteractionNotAllowed : nil })
        defaults.set(Self.old, forKey: Self.key)
        let settings = store(defaults, gate)
        door.shut = true
        settings.moveOld()
        #expect(defaults.data(forKey: Self.key) == Self.old, "it goes only once the Keychain gives it back")
        #expect(settings.data(Self.key) == Self.old)
        #expect(!settings.isUnreadable(Self.key))

        door.shut = false
        #expect(settings.data(Self.key) == Self.old)
        #expect(defaults.object(forKey: Self.key) == nil)

        // Moved, and locked at a launch: there is one, nobody may take it for none.
        door.shut = true
        let locked = store(defaults, gate)
        #expect(locked.data(Self.key) == nil)
        #expect(locked.isUnreadable(Self.key))
        door.shut = false
        #expect(!locked.isUnreadable(Self.key))
        #expect(locked.data(Self.key) == Self.old)
        #expect(!locked.isUnreadable("startReihen"))
    }

    @Test func aValueInTheUserDefaultsIsNewer() throws {
        let defaults = TestDefaults.make(for: Self.self)
        defer { TestDefaults.remove(for: Self.self) }
        let gate = SecretGate(memoryOnly: true)
        store(defaults, gate).set(Self.old, Self.key)
        defaults.set(Self.new, forKey: Self.key)
        #expect(store(defaults, gate).data(Self.key) == Self.new)
        #expect(try kept(gate) == Self.new)
        #expect(defaults.object(forKey: Self.key) == nil)
    }

    @Test func changesAreToldAndNeverReachTheSettingsFile() throws {
        let defaults = TestDefaults.make(for: Self.self)
        defer { TestDefaults.remove(for: Self.self) }
        let gate = SecretGate(memoryOnly: true)
        let settings = store(defaults, gate)
        let told = Door.Count()
        let observer = NotificationCenter.default.addObserver(forName: ProtectedSettings.didChange, object: nil, queue: nil) { _ in
            told.up()
            // An observer reads the settings again.
            _ = settings.data(Self.key)
        }
        defer { NotificationCenter.default.removeObserver(observer) }
        #expect(settings.set(Self.old, Self.key))
        settings.set(Self.old, Self.key)
        #expect(told.value == 1, "the same value is no change")
        #expect(try kept(gate) == Self.old)
        #expect(defaults.object(forKey: Self.key) == nil)
        settings.set(nil, Self.key)
        #expect(told.value == 2)
        #expect(try kept(gate) == nil)
        #expect(settings.data(Self.key) == nil)
    }

    @Test func movingBetweenProfilesByName() throws {
        let defaults = TestDefaults.make(for: Self.self)
        defer { TestDefaults.remove(for: Self.self) }
        let gate = SecretGate(memoryOnly: true)
        let values = SettingValues(defaults: defaults, protected: store(defaults, gate))
        let aside = "seerrServerParked|https://media.example.com|anna"
        values.set(Self.old, forKey: Self.key)
        values.set("auto", forKey: "seerrModus")
        values.set(try #require(values.object(forKey: Self.key)), forKey: aside)
        values.removeObject(forKey: Self.key)
        #expect(values.object(forKey: aside) as? Data == Self.old)
        #expect(values.object(forKey: Self.key) == nil)
        #expect(defaults.object(forKey: aside) == nil)
        #expect(defaults.string(forKey: "seerrModus") == "auto")
        #expect(!values.cannotRead([aside, "seerrModus"]))
    }
}

/// What a test changes from outside while a closure looks at it.
final class Door: @unchecked Sendable {
    private let lock = NSLock()
    private var isShut = false
    var shut: Bool { get { lock.withLock { isShut } } set { lock.withLock { isShut = newValue } } }

    final class Count: @unchecked Sendable {
        private let lock = NSLock()
        private var count = 0
        var value: Int { lock.withLock { count } }
        func up() { lock.withLock { count += 1 } }
    }
}
