import Foundation
import Security
import JellyfinKit
#if SWIFTLY_MUSIC
import SwiftlyMusicCore
#else
import SwiftlyCore
#endif

/// **What the Player and Music tell each other on this device: that this person supports, and the look they chose.**
///
/// Each app writes one small Keychain entry of its own and only reads the other's. It stays on this device, holds no name,
/// no receipt and no key, and nothing waits for it: a write that fails leaves one line in the log.
///
/// **An app writes only what its own store (or its own connected licence) says, never what it read here.** Otherwise the two
/// would keep each other's support alive after it has ended.
struct PassedOn: Codable, Equatable, Sendable {
    static let service = "de.paulherter.swiftly.passedon"
    /// The Player's entry, and the one of Swiftly Music beside it.
    static let account = "support"
    static let musicAccount = "support.music"
    #if SWIFTLY_MUSIC
    static let mine = musicAccount, other = account
    #else
    static let mine = account, other = musicAccount
    #endif
    /// How long a subscription counts beyond its paid period (a late renewal, a device that was offline).
    static let grace: TimeInterval = 10 * 24 * 60 * 60

    enum Plan: String, Codable, Sendable { case monthly, yearly, lifetime }

    var v = 1
    var supporter: Bool
    var plan: Plan?
    /// The last second it counts; `nil` without an end and without support.
    var until: Int?
    var owned: [String]
    var selection: LookSelection?
    var written: Int

    /// `renews`: the end of the paid period as the App Store last said, `nil` when it said nothing this time. Then the
    /// earlier end stays: without a new answer it never moves by itself.
    init(supporter: Bool, plan: Plan?, renews: Date?, earlier: PassedOn?, owned: [String], selection: LookSelection?, now: Date) {
        self.supporter = supporter
        self.plan = supporter ? plan : nil
        self.owned = owned.sorted()
        self.selection = selection
        written = Int(now.timeIntervalSince1970)
        guard supporter, plan == .monthly || plan == .yearly else { return }
        if let renews {
            until = Int(max(renews, now).addingTimeInterval(Self.grace).timeIntervalSince1970)
        } else if let known = earlier?.until, earlier?.plan == plan {
            until = known
        } else {
            until = Int(now.addingTimeInterval(Self.grace).timeIntervalSince1970)
        }
    }

    /// The other app's person supports, and that has not run out.
    func counts(at now: Date) -> Bool {
        supporter && until.map { TimeInterval($0) > now.timeIntervalSince1970 } ?? true
    }

    /// Every field is there, an empty one as `null`: the reader tells "none" from "not known".
    func encode(to encoder: any Encoder) throws {
        var box = encoder.container(keyedBy: CodingKeys.self)
        try box.encode(v, forKey: .v)
        try box.encode(supporter, forKey: .supporter)
        try box.encode(plan, forKey: .plan)
        try box.encode(until, forKey: .until)
        try box.encode(owned, forKey: .owned)
        try box.encode(selection, forKey: .selection)
        try box.encode(written, forKey: .written)
    }
}

/// Writes this app's note and reads the other's, one after the other and away from the main thread.
actor PassedOnWriter {
    static let shared = PassedOnWriter(mine: { KeychainSecretStore(service: service(), accessGroup: group()) },
                                       other: KeychainSecretStore(service: service()))

    /// Made at the first write: finding the group asks the Keychain.
    private let makeMine: @Sendable () -> any SecretStore
    private lazy var mine: any SecretStore = makeMine()
    private let other: any SecretStore
    private let account: String, otherAccount: String

    init(mine: @escaping @Sendable () -> any SecretStore, other: any SecretStore,
         account: String = PassedOn.mine, otherAccount: String = PassedOn.other) {
        makeMine = mine
        self.other = other
        self.account = account
        self.otherAccount = otherAccount
    }

    init(store: any SecretStore) { self.init(mine: { store }, other: store) }

    /// The Keychain group both apps may open. It is the Player's own, so the Player names none (the first one of its
    /// entitlements). Music's first group is its own: it names the Player's, with the team's prefix as the system has it.
    static func group() -> String? {
        #if SWIFTLY_MUSIC
        let probe: [String: Any] = [kSecClass as String: kSecClassGenericPassword,
                                    kSecAttrService as String: PassedOn.service + ".group", kSecAttrAccount as String: "group"]
        var add = probe
        add[kSecValueData as String] = Data()
        add[kSecAttrAccessible as String] = kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly
        _ = SecretGate.shared.add(add as CFDictionary)
        var ask = probe
        ask[kSecReturnAttributes as String] = true
        var found: CFTypeRef?
        guard SecretGate.shared.copyMatching(ask as CFDictionary, &found) == errSecSuccess,
              let own = (found as? [String: Any])?[kSecAttrAccessGroup as String] as? String else { return nil }
        return playerGroup(own: own)
        #else
        nil
        #endif
    }

    /// `TEAM.de.paulherter.swiftly.music` → `TEAM.de.paulherter.swiftly`
    static func playerGroup(own: String) -> String? {
        guard let team = own.split(separator: ".").first, own.hasPrefix("\(team).de.paulherter.swiftly") else { return nil }
        return "\(team).de.paulherter.swiftly"
    }

    /// The other app's note; `nil` when there is none or it cannot be read now. Then what was read last goes on counting.
    func read() -> PassedOn? {
        guard let text = try? other.get(name: otherAccount) else { return nil }
        return try? JSONDecoder().decode(PassedOn.self, from: Data(text.utf8))
    }

    /// A proof run has its own entry, like its accounts.
    static func service(arguments: [String] = ProcessInfo.processInfo.arguments) -> String {
        ProofIsolation.keychainService(arguments: arguments) == ProofIsolation.realKeychainService
            ? PassedOn.service : PassedOn.service + ".proof"
    }

    func write(supporter: Bool, plan: PassedOn.Plan?, renews: Date?, owned: [String], selection: LookSelection?,
               now: Date = .now) {
        do {
            let earlier = try? mine.get(name: account).flatMap {
                try JSONDecoder().decode(PassedOn.self, from: Data($0.utf8))
            }
            let note = PassedOn(supporter: supporter, plan: plan, renews: renews, earlier: earlier,
                                owned: owned, selection: selection, now: now)
            let encoder = JSONEncoder()
            encoder.outputFormatting = .sortedKeys
            try mine.set(name: account, value: String(decoding: encoder.encode(note), as: UTF8.self))
        } catch {
            AppLog.writeOut("[Support] note for our other app not written")
        }
    }
}

/// The other app's note as last read: it counts until its own end, also while the Keychain cannot be read (right after a
/// restart of the device, before the first unlock).
enum PassedOnShelf {
    private static let key = "support.passedOn.other"

    static func load(_ defaults: UserDefaults = .standard) -> PassedOn? {
        defaults.data(forKey: key).flatMap { try? JSONDecoder().decode(PassedOn.self, from: $0) }
    }

    static func save(_ note: PassedOn, _ defaults: UserDefaults = .standard) {
        if let data = try? JSONEncoder().encode(note) { defaults.set(data, forKey: key) }
    }
}
