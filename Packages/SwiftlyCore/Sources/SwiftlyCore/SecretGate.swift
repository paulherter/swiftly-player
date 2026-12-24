import Foundation
import Security

/// **The one door to the Keychain for the app's accounts and secrets.**
///
/// `Keychain` (the app's wrapper) and `KeychainSecretStore` (the core's secrets) reach the system only through
/// this type. A DEBUG `-SwiftlyLiveMemory` run (a fixture server on a Mac or device that holds real accounts) keeps
/// everything it writes in this process and reads nothing from the Keychain, so it can neither find nor switch to
/// a stored account (a 401 signs the fixture account out and the app moves on to the next stored account), and never
/// leaves an entry behind. A Release build always uses the system Keychain, and so does every other launch.
///
/// Nothing outside this file may call `SecItem…` for accounts; `SecretGateTests` fails on a new call site.
public final class SecretGate: @unchecked Sendable {
    /// The gate every store of this process uses.
    public static let shared = SecretGate(memoryOnly: ProofIsolation.usesMemoryOnly())

    /// `true`: entries live in this process only and the system Keychain is never called.
    public let memoryOnly: Bool

    private let lock = NSLock()
    private var memory: [String: Data] = [:]

    /// Tests only: what the system would answer to a read instead of the entry; `nil` reads it.
    private let refusal: (@Sendable (_ oldKeychain: Bool) -> OSStatus?)?

    public init(memoryOnly: Bool) {
        self.memoryOnly = memoryOnly
        refusal = nil
    }

    init(refusing refusal: @escaping @Sendable (_ oldKeychain: Bool) -> OSStatus?) {
        memoryOnly = true
        self.refusal = refusal
    }

    #if DEBUG
    /// Tests and proof runs only: the entries this answers `true` for read like a locked keychain, for the app's `Keychain` and
    /// for the core's store alike. Locked on one side only, the core still read the entry and moved the accounts waiting next
    /// to it, which a locked keychain never allows. `-SwiftlyKeychainLocked <seconds>` locks all of them for that long after
    /// the launch.
    public nonisolated(unsafe) static var locked: (_ account: String) -> Bool = {
        let arguments = ProcessInfo.processInfo.arguments
        guard let at = arguments.firstIndex(of: "-SwiftlyKeychainLocked"), at + 1 < arguments.count,
              let seconds = Double(arguments[at + 1]) else { return { _ in false } }
        let end = Date().addingTimeInterval(seconds)
        return { _ in Date() < end }
    }()
    #endif

    // MARK: The four calls the stores use (same shape as the `SecItem…` calls they replace)

    public func copyMatching(_ query: CFDictionary, _ result: UnsafeMutablePointer<CFTypeRef?>?) -> OSStatus {
        #if DEBUG
        if let account = (query as? [String: Any])?[kSecAttrAccount as String] as? String, Self.locked(account) {
            return errSecInteractionNotAllowed
        }
        #endif
        guard memoryOnly else { return SecItemCopyMatching(query, result) }
        guard let slot = Self.slot(query) else { return errSecParam }
        if let refused = refusal?(slot.hasSuffix("old")) { return refused }
        lock.lock()
        let found = memory[slot]
        lock.unlock()
        guard let found else { return errSecItemNotFound }
        if (query as? [String: Any])?[kSecReturnData as String] as? Bool == true { result?.pointee = found as CFData }
        return errSecSuccess
    }

    public func add(_ attributes: CFDictionary) -> OSStatus {
        guard memoryOnly else { return SecItemAdd(attributes, nil) }
        guard let slot = Self.slot(attributes), let data = (attributes as? [String: Any])?[kSecValueData as String] as? Data
        else { return errSecParam }
        lock.lock()
        defer { lock.unlock() }
        guard memory[slot] == nil else { return errSecDuplicateItem }
        memory[slot] = data
        return errSecSuccess
    }

    public func update(_ query: CFDictionary, _ new: CFDictionary) -> OSStatus {
        guard memoryOnly else { return SecItemUpdate(query, new) }
        guard let slot = Self.slot(query) else { return errSecParam }
        lock.lock()
        defer { lock.unlock() }
        guard memory[slot] != nil else { return errSecItemNotFound }
        if let data = (new as? [String: Any])?[kSecValueData as String] as? Data { memory[slot] = data }
        return errSecSuccess
    }

    @discardableResult
    public func delete(_ query: CFDictionary) -> OSStatus {
        guard memoryOnly else { return SecItemDelete(query) }
        guard let slot = Self.slot(query) else { return errSecParam }
        lock.lock()
        defer { lock.unlock() }
        return memory.removeValue(forKey: slot) == nil ? errSecItemNotFound : errSecSuccess
    }

    /// The account names of every entry `query` (class, service and keychain, no account) matches: names only, no value is
    /// read. `nil` when they cannot be listed.
    func names(_ query: [String: Any]) -> [String]? {
        guard let service = query[kSecAttrService as String] as? String, query[kSecAttrAccount as String] == nil else { return nil }
        guard memoryOnly else {
            var all = query
            all[kSecReturnAttributes as String] = true
            all[kSecMatchLimit as String] = kSecMatchLimitAll
            var found: CFTypeRef?
            switch SecItemCopyMatching(all as CFDictionary, &found) {
            case errSecSuccess: return (found as? [[String: Any]])?.compactMap { $0[kSecAttrAccount as String] as? String }
            case errSecItemNotFound: return []
            default: return nil
            }
        }
        let old = (query[kSecUseDataProtectionKeychain as String] as? Bool) == false
        if let refused = refusal?(old), refused != errSecItemNotFound { return nil }
        lock.lock()
        defer { lock.unlock() }
        return memory.keys.compactMap { slot in
            let parts = slot.components(separatedBy: "\u{1f}")
            return parts.count == 3 && parts[0] == service && parts[2] == (old ? "old" : "new") ? parts[1] : nil
        }
    }

    /// Service, account and which of the two Mac keychains (the old file one is `kSecUseDataProtectionKeychain: false`).
    private static func slot(_ dictionary: CFDictionary) -> String? {
        guard let d = dictionary as? [String: Any], let service = d[kSecAttrService as String] as? String,
              let account = d[kSecAttrAccount as String] as? String else { return nil }
        let old = (d[kSecUseDataProtectionKeychain as String] as? Bool) == false
        return "\(service)\u{1f}\(account)\u{1f}\(old ? "old" : "new")"
    }
}
