import Foundation
import Security

/// `SecretStore` over the Keychain (generic passwords), **the same entries as the app's `Keychain`
/// wrapper** (`Sources/Shared/Keychain.swift`): service `de.paulherter.swiftly`, no access group (the
/// first one of the entitlements), `AfterFirstUnlockThisDeviceOnly`, on the Mac the data-protection
/// keychain with a one-time migration from the old file keychain, add first and update on a duplicate
/// (never delete first, so a kill in between cannot leave no entry), and delete in both keychains.
public final class KeychainSecretStore: SecretStore {
    private let service: String
    private let accessGroup: String?
    private let dataProtection: Bool
    private let gate: SecretGate
    /// Names whose entry exists but could not be read (device locked, Keychain error): not "absent", so `remove` keeps
    /// them. Otherwise the core would see no accounts and the next save would delete the only copy (u7-1).
    private let unreadableLock = NSLock()
    private nonisolated(unsafe) var unreadable: Set<String> = []

    /// - Parameter dataProtection: Mac only; `false` skips the data-protection keychain and the migration
    ///   (an unsigned test host has no entitlement for it).
    /// - Parameter gate: the door to the system Keychain; a memory-only gate (`-SwiftlyLiveMemory`) never touches it.
    public init(service: String = "de.paulherter.swiftly", accessGroup: String? = nil, dataProtection: Bool = true,
                gate: SecretGate = .shared) {
        self.service = service
        self.accessGroup = accessGroup
        self.dataProtection = dataProtection
        self.gate = gate
    }

    func query(_ name: String, oldCache: Bool = false) -> [String: Any] {
        var query: [String: Any] = [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: service,
            kSecAttrAccount as String: name,
        ]
        if let accessGroup { query[kSecAttrAccessGroup as String] = accessGroup }
        #if os(macOS)
        if dataProtection { query[kSecUseDataProtectionKeychain as String] = !oldCache }
        #endif
        return query
    }

    /// `nil` only when there is no entry. A Keychain that fails (locked, interaction not allowed ...) throws
    /// `SecretError.Unreadable`, so the core never takes "could not read" for "no accounts" and deletes them.
    public func get(name: String) throws -> String? {
        if let data = try read(name) { return try text(data, name) }
        #if os(macOS)
        // One-time migration; the old entry stays, so an older version keeps its login.
        guard dataProtection, let old = try read(name, oldCache: true) else { return nil }
        _ = save(old, name)
        return try text(old, name)
        #else
        return nil
        #endif
    }

    /// An item whose bytes are no UTF-8 text is a damaged item, not an absent one: it counts as unreadable (so `remove`
    /// keeps it) and throws, instead of answering `nil` ("no accounts") and letting the next save delete it (u7-1).
    private func text(_ data: Data, _ name: String) throws -> String {
        if let value = String(data: data, encoding: .utf8) { return value }
        unreadableLock.lock()
        unreadable.insert(name)
        unreadableLock.unlock()
        throw SecretError.Unreadable(detail: "Keychain item is not text")
    }

    public func set(name: String, value: String) throws {
        let status = save(Data(value.utf8), name)
        guard status == errSecSuccess else { throw SecretError.Unwritable(detail: "Keychain status \(status)") }
    }

    /// Throws when the entry is still there: a sign-out must not look done. No entry, and no such keychain for this build,
    /// are fine.
    public func remove(name: String) throws {
        unreadableLock.lock()
        let keep = unreadable.contains(name)
        unreadableLock.unlock()
        if keep { return }
        try gone(gate.delete(query(name) as CFDictionary))
        #if os(macOS)
        // An old entry belongs to the program that made it and may refuse; that must not stop a sign-out for good.
        if dataProtection { gate.delete(query(name, oldCache: true) as CFDictionary) }
        #endif
    }

    private func gone(_ status: OSStatus) throws {
        guard [errSecSuccess, errSecItemNotFound, errSecMissingEntitlement].contains(status)
        else { throw SecretError.Unwritable(detail: "Keychain status \(status)") }
    }

    private func read(_ name: String, oldCache: Bool = false) throws -> Data? {
        var request = query(name, oldCache: oldCache)
        request[kSecReturnData as String] = true
        request[kSecMatchLimit as String] = kSecMatchLimitOne
        var found: CFTypeRef?
        let status = gate.copyMatching(request as CFDictionary, &found)
        let data = found as? Data
        // Of the Mac's old keychain only "locked" is a failure; its other errors say that there is no such store (as in
        // `Sources/Shared/Keychain.swift`).
        let absent = status == errSecItemNotFound || (oldCache && status != errSecSuccess && status != errSecInteractionNotAllowed)
        // Success without the bytes says that there is an entry, not that there is none.
        let failed = !absent && data == nil
        unreadableLock.lock()
        if failed { unreadable.insert(name) } else { unreadable.remove(name) }
        unreadableLock.unlock()
        if failed { throw SecretError.Unreadable(detail: "Keychain status \(status)") }
        return absent ? nil : data
    }

    @discardableResult
    func save(_ data: Data, _ name: String) -> OSStatus {
        var add = query(name)
        add[kSecValueData as String] = data
        add[kSecAttrAccessible as String] = kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly
        var status = gate.add(add as CFDictionary)
        if status == errSecDuplicateItem {
            let new: [String: Any] = [
                kSecValueData as String: data,
                kSecAttrAccessible as String: kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly,
            ]
            status = gate.update(query(name) as CFDictionary, new as CFDictionary)
        }
        return status
    }
}

