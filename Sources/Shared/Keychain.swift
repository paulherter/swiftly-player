import Foundation
import OSLog
import Security
#if SWIFTLY_MUSIC
#if canImport(SwiftlyMusicCore)
import SwiftlyMusicCore
#endif
#else
import SwiftlyCore
#endif

/// Minimal Keychain access for the access token.
/// Deliberately not UserDefaults: the token is a full server credential.
///
/// **On the Mac there are two keychains, which is the reason for half this
/// file.** The old, file-based one ties the right to **modify** an entry to the
/// signature of the program that created it. The newer one, the only one on iOS
/// and tvOS, ties it to the access group from the entitlements.
///
/// This cost an evening: Apple required the Mac app to be named `Swiftly`
/// instead of `Swiftly-macOS`. After the rename it was a different program from
/// the old keychain's point of view. **Reading still worked, writing did not**,
/// and `save` failed silently in a `catch` while `load` kept returning the old
/// state. It showed up as "the app does not remember the chosen profile": the
/// switch was in memory, the keychain kept the old pointer.
///
/// It is not just us. **Every Mac user updating from build <= 8 has an entry
/// from `Swiftly-macOS`**: they stay signed in, but every change to the account
/// would be silently lost. On a fresh machine none of this is visible, which is
/// why it would have survived any check done on a new machine.
enum Keychain {
    private static let log = Logger(subsystem: "de.paulherter.swiftly", category: "keychain")
    /// A DEBUG proof or fixture launch uses its own service (`ProofIsolation`), so it can never write accounts into the
    /// Keychain items of the real app; a Release build always has the real one.
    private static let service = ProofIsolation.keychainService()
    /// The only door to the system Keychain; a `-SwiftlyLiveMemory` run keeps its entries in memory instead (`SecretGate`).
    private static let gate = SecretGate.shared

    enum Failure: Error, CustomStringConvertible {
        case write(OSStatus)
        case read(OSStatus)

        var description: String {
            switch self {
            case let .write(s): "Keychain schreiben fehlgeschlagen: \(Keychain.text(s))"
            case let .read(s):     "Keychain lesen fehlgeschlagen: \(Keychain.text(s))"
            }
        }
    }

    static func text(_ status: OSStatus) -> String {
        SecCopyErrorMessageString(status, nil) as String? ?? "OSStatus \(status)"
    }

    /// The base query, explicitly for the keychain tied to the access group on the
    /// Mac.
    ///
    /// **`kSecUseDataProtectionKeychain` exists only on the Mac.** On iOS and tvOS
    /// this keychain is the only one; the key would have no effect there, and the
    /// `#if` says exactly that instead of leaving it unsaid.
    private static func query(_ key: String, oldCache: Bool = false) -> [String: Any] {
        var q: [String: Any] = [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: service,
            kSecAttrAccount as String: key,
        ]
        #if os(macOS)
        q[kSecUseDataProtectionKeychain as String] = !oldCache
        #endif
        return q
    }

    /// Throws instead of failing silently; otherwise you only notice at the next
    /// launch that nothing was saved.
    static func save(_ data: Data, key: String) throws {
        #if DEBUG
        if snapshotBlind { return }
        #endif
        let query = query(key)

        var add = query
        add[kSecValueData as String] = data
        // AfterFirstUnlock, not WhenUnlocked: the app keeps playing with the audio
        // background mode while the device is locked, and reports progress meanwhile.
        // As long as the session is in memory that works with WhenUnlocked too, but as
        // soon as something restarts the app in the locked state, the entry would be
        // unreadable and the login gone. `ThisDeviceOnly` keeps it out of foreign
        // backups: a server credential does not belong on another device.
        add[kSecAttrAccessible as String] = kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly

        // **Create, and overwrite an existing entry; never delete first.**
        //
        // A `SecItemDelete` used to precede this. Between delete and create there is a
        // window of a few microseconds, and anyone terminated in exactly that window
        // (memory pressure, crash, iOS kill) ends up with **no** entry rather than a
        // stale one. The user sees the login screen and does not know why. That is the
        // costliest imaginable outcome for the cheapest imaginable cause.
        //
        // The deletion still had a purpose, and it is not lost: it made sure an old
        // entry got today's protection level. `SecItemUpdate` only changes what it is
        // told, which is why `kSecAttrAccessible` is listed explicitly here. Without it,
        // an entry from an older version would silently keep its old level.
        var status = gate.add(add as CFDictionary)
        if status == errSecDuplicateItem {
            let new: [String: Any] = [
                kSecValueData as String: data,
                kSecAttrAccessible as String: kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly,
            ]
            status = gate.update(query as CFDictionary, new as CFDictionary)
        }
        guard status == errSecSuccess else { throw Failure.write(status) }
    }

    #if DEBUG
    /// Snapshot tests only (`Tests/SwiftUIParity`): the key store is not touched, so a headless render never waits
    /// on the system's key service. Does not exist in release builds.
    nonisolated(unsafe) static var snapshotBlind = false

    /// Tests and proof runs only: the entries this answers `true` for read like a locked keychain, for the core too
    /// (`SecretGate.locked`).
    static var locked: (String) -> Bool {
        get { SecretGate.locked }
        set { SecretGate.locked = newValue }
    }
    #endif

    /// `nil` also when the entry could not be read. Whoever decides, writes or deletes because "there is nothing" asks
    /// ``find(key:)`` instead.
    static func load(key: String) -> Data? { try? find(key: key) }

    /// `nil` only when there is no entry; a keychain that cannot be read (locked before the first unlock, a system error)
    /// throws `Failure.read`.
    static func find(key: String) throws -> Data? {
        #if DEBUG
        if snapshotBlind { return nil }
        #endif
        // A failed read ends here: the old store below may hold an older state, and the migration would write it over the
        // entry that is only unreadable right now.
        if let data = try read(key) { return data }

        #if os(macOS)
        // **One-time migration.** Nothing is in the new store, perhaps something in the
        // old one, then it should be brought here. The old entry stays: someone who
        // starts an older version again should not suddenly be signed out. The same
        // form as taking over the single session in `AppModel.loadBundle()`.
        guard let alt = try read(key, oldCache: true) else { return nil }
        log.info("Umzug aus dem alten Schlüsselbund: \(key, privacy: .public)")
        do {
            try save(alt, key: key)
        } catch {
            // The migration is an improvement, not a requirement. If it fails, whatever is
            // in the old store still applies; reading always worked there.
            log.error("Umzug fehlgeschlagen: \(String(describing: error), privacy: .public)")
        }
        return alt
        #else
        return nil
        #endif
    }

    private static func read(_ key: String, oldCache: Bool = false) throws -> Data? {
        var query = query(key, oldCache: oldCache)
        query[kSecReturnData as String] = true
        query[kSecMatchLimit as String] = kSecMatchLimitOne
        var out: CFTypeRef?
        let status = gate.copyMatching(query as CFDictionary, &out)
        switch status {
        case errSecSuccess:
            // Success without the bytes says that there is an entry, not that there is none.
            guard let data = out as? Data else { throw Failure.read(errSecDecode) }
            return data
        case errSecItemNotFound: return nil
        default:
            log.error("Lesen: \(text(status), privacy: .public)")
            // A build without the entitlement never had an entry in the new store. The old one of the Mac counts as unreadable
            // only while it is locked; its other errors say that there is no such store.
            if status == errSecMissingEntitlement || (oldCache && status != errSecInteractionNotAllowed) { return nil }
            throw Failure.read(status)
        }
    }

    /// Deletes in **both** stores.
    ///
    /// Otherwise the old entry would remain after signing out and the next launch
    /// would bring it back via the migration, leaving the user signed in again
    /// without doing anything.
    ///
    /// `false` when the entry is still there. No entry, and no such keychain for this build, count as gone.
    @discardableResult
    static func delete(key: String) -> Bool {
        #if DEBUG
        if snapshotBlind { return true }
        #endif
        let status = gate.delete(query(key) as CFDictionary)
        #if os(macOS)
        // An old entry belongs to the program that made it and may refuse; that must not stop a sign-out for good.
        gate.delete(query(key, oldCache: true) as CFDictionary)
        #endif
        if [errSecSuccess, errSecItemNotFound, errSecMissingEntitlement].contains(status) { return true }
        log.error("Löschen: \(text(status), privacy: .public)")
        return false
    }
}
