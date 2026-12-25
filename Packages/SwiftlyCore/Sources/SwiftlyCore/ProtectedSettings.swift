import Foundation

/// **The settings that belong in the Keychain.** Where Seerr (and the music server beside it) is for a media server, together
/// with the headers of a gateway in front of it. They keep their settings name (`seerrServer|<server>`) and are read and written
/// here instead of in `UserDefaults`; the settings sync carries them as before.
///
/// A value found in `UserDefaults` counts as newer than the one in the Keychain and moves over; it goes
/// from `UserDefaults` only once the Keychain gives it back.
public final class ProtectedSettings: @unchecked Sendable {
    public static let shared = ProtectedSettings()
    /// Posted by every change, like `UserDefaults.didChangeNotification` for the other settings.
    public static let didChange = Notification.Name("SwiftlyProtectedSettingChanged")

    private let defaults: UserDefaults
    private let secrets: KeychainSecretStore
    private let gate: SecretGate
    private let lock = NSLock()
    /// What was read or written in this launch; `.some(nil)`: there is none. The sync compares the settings after every change of
    /// any of them, too often to ask the Keychain each time.
    private var held: [String: Data?] = [:]
    /// Moved values that still have to go from `UserDefaults`.
    private var moved: [String: Data] = [:]

    public convenience init() {
        self.init(defaults: .standard, service: ProofIsolation.keychainService(), dataProtection: true, gate: .shared)
    }

    init(defaults: UserDefaults, service: String, dataProtection: Bool, gate: SecretGate) {
        self.defaults = defaults
        self.gate = gate
        secrets = KeychainSecretStore(service: service, dataProtection: dataProtection, gate: gate)
    }

    /// Whether the setting `key` is kept here: `seerrServer` and `droppedneedleServer` with any suffix, also as the copy put aside
    /// for another profile (`…Parked`, `…Kept`). The core's `is_protected_setting`.
    public static func holds(_ key: String) -> Bool {
        var name = key.split(separator: "|", omittingEmptySubsequences: false).first.map(String.init) ?? key
        for ending in ["Parked", "Kept"] where name.hasSuffix(ending) { name.removeLast(ending.count); break }
        return ["seerrServer", "droppedneedleServer"].contains(name)
    }

    /// The value, `nil` when there is none or it cannot be read now (``isUnreadable(_:)`` tells which).
    public func data(_ key: String) -> Data? { locked { (try? read(key)) ?? nil } }

    /// The Keychain does not give the value now (locked). That is not "there is none": nobody may be told so.
    public func isUnreadable(_ key: String) -> Bool {
        guard Self.holds(key) else { return false }
        return locked {
            do { _ = try read(key); return false } catch { return true }
        }
    }

    /// Stores `value`, `nil` removes it. `false` when the Keychain did not take it: then it counts for this launch only.
    @discardableResult
    public func set(_ value: Data?, _ key: String) -> Bool {
        let (changed, kept) = locked { () -> (Bool, Bool) in
            let before = (try? read(key)) ?? nil
            let kept = write(value, key)
            held[key] = .some(value)
            // Also after a write that failed: the old value must not come back over the new one.
            if let old = defaults.data(forKey: key) { moved[key] = old }
            return (before != value, kept)
        }
        if changed { NotificationCenter.default.post(name: Self.didChange, object: nil) }
        return kept
    }

    /// Every key that holds a value here, in the Keychain or in `UserDefaults`; `nil` when the Keychain does not say.
    public func keys() -> [String]? {
        var query = secrets.query("")
        query[kSecAttrAccount as String] = nil
        guard let names = gate.names(query) else { return nil }
        return Set(names + defaults.dictionaryRepresentation().keys).filter(Self.holds).sorted()
    }

    /// At the launch: moves the values in `UserDefaults` to the Keychain, for every server. What cannot move now stays there.
    public func moveOld() {
        let old = defaults.dictionaryRepresentation().keys.filter(Self.holds)
        locked { for key in old { _ = try? read(key) } }
    }

    /// `UserDefaults` tells its observers inside the write, and they read the settings: nothing is removed there behind the lock.
    private func locked<T>(_ work: () -> T) -> T {
        let (out, gone) = lock.withLock { () -> (T, [String: Data]) in
            let out = work()
            defer { moved = [:] }
            return (out, moved)
        }
        for (key, value) in gone where defaults.data(forKey: key) == value { defaults.removeObject(forKey: key) }
        return out
    }

    // MARK: Behind the lock

    private func read(_ key: String) throws -> Data? {
        if let old = defaults.data(forKey: key) {
            // Gone from `UserDefaults` only when the Keychain has it.
            guard write(old, key), let text = try? secrets.get(name: key), Data(text.utf8) == old else { return old }
            held[key] = .some(old)
            moved[key] = old
            return old
        }
        if let known = held[key] { return known }
        let found = try secrets.get(name: key).map { Data($0.utf8) }
        held[key] = .some(found)
        return found
    }

    private func write(_ value: Data?, _ key: String) -> Bool {
        do {
            if let value {
                guard let text = String(data: value, encoding: .utf8) else { return false }
                try secrets.set(name: key, value: text)
            } else {
                try secrets.remove(name: key)
            }
            return true
        } catch { return false }
    }
}

/// `UserDefaults` and ``ProtectedSettings`` as one: for code that moves settings by their name, whatever they hold.
public struct SettingValues {
    private let defaults: UserDefaults
    private let protected: ProtectedSettings

    public init(defaults: UserDefaults = .standard, protected: ProtectedSettings = .shared) {
        self.defaults = defaults
        self.protected = protected
    }

    public func object(forKey key: String) -> Any? {
        ProtectedSettings.holds(key) ? protected.data(key) : defaults.object(forKey: key)
    }

    public func string(forKey key: String) -> String? { object(forKey: key) as? String }

    public func set(_ value: Any, forKey key: String) {
        if ProtectedSettings.holds(key) { protected.set(value as? Data, key) } else { defaults.set(value, forKey: key) }
    }

    public func removeObject(forKey key: String) {
        if ProtectedSettings.holds(key) { protected.set(nil, key) } else { defaults.removeObject(forKey: key) }
    }

    /// Whether one of `keys` cannot be read now, so nothing may move.
    public func cannotRead(_ keys: some Sequence<String>) -> Bool {
        keys.contains { ProtectedSettings.holds($0) && protected.isUnreadable($0) }
    }
}
