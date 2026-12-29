import Foundation

/// **The Apple product IDs of the supporter plans.** The same IDs in App Store Connect and in
/// the local StoreKit file. The Android IDs (`supporter`, `supporter_yearly`, `supporter_lifetime`) are the
/// Play Console's and live in the Android app.
///
/// Swiftly Music sells the same three plans under IDs of its own: the App Store ties a product to one app. Which ones
/// count is decided by the app that runs; a purchase in the other one arrives through `PassedOn`.
public enum SupportProductID {
    /// This process is Swiftly Music.
    static let music = isMusic(Bundle.main.bundleIdentifier)
    private static let base = prefix(music: music)

    /// Auto-renewable subscription, group "Swiftly Supporter", one month.
    public static let monthly = base + ".monthly"
    /// Auto-renewable subscription, the same group, one year.
    public static let yearly = base + ".yearly"
    /// Non-consumable, bought once.
    public static let lifetime = base + ".lifetime"

    /// Plans and tips, in the order the sheet shows them. Tips are the Player's.
    public static let all: [String] = [monthly, yearly, lifetime] + (music ? [] : SupportTip.ordered.map(\.productID))

    static func isMusic(_ bundle: String?) -> Bool {
        bundle == "de.paulherter.swiftly.music" || bundle?.hasPrefix("de.paulherter.swiftly.music.") == true
    }

    static func prefix(music: Bool) -> String {
        music ? "de.paulherter.swiftly.music.supporter" : "de.paulherter.swiftly.supporter"
    }

    /// Which plan a product ID stands for; `nil` for anything that is not ours.
    public static func plan(for productID: String) -> SupportPlan? {
        switch productID {
        case monthly: .monthly
        case yearly: .yearly
        case lifetime: .lifetime
        default: SupportTip(productID: productID) == nil ? nil : .tip
        }
    }
}

/// One line of the App Store's purchase history, reduced to what the standing needs.
public struct SupportPurchaseRecord: Sendable, Equatable {
    public let productID: String
    public let purchaseDate: Date
    /// The first purchase of a subscription; the same as `purchaseDate` otherwise.
    public let originalPurchaseDate: Date
    /// Subscriptions only: the end of the paid period.
    public let expirationDate: Date?
    /// Refunded or revoked by Apple.
    public let isRevoked: Bool
    /// Listed among the current entitlements by the App Store. This also covers a billing
    /// grace period, in which the paid period is over but access stays.
    public let isCurrentEntitlement: Bool

    public init(productID: String, purchaseDate: Date, originalPurchaseDate: Date? = nil,
                expirationDate: Date? = nil, isRevoked: Bool = false, isCurrentEntitlement: Bool = false) {
        self.productID = productID
        self.purchaseDate = purchaseDate
        self.originalPurchaseDate = originalPurchaseDate ?? purchaseDate
        self.expirationDate = expirationDate
        self.isRevoked = isRevoked
        self.isCurrentEntitlement = isCurrentEntitlement
    }
}

/// **What the purchase history says about this Apple Account right now.**
public enum SupportStanding: Sendable, Equatable {
    /// Supports. `renews` is the end of the paid period for a subscription, `nil` otherwise.
    case active(plan: SupportPlan, since: Date, renews: Date?)
    /// Supported once, but it is over: the subscription ran out, or everything was refunded.
    case ended
    /// The history has nothing of ours (new device, no connection yet, never bought).
    /// The caller keeps what it has stored.
    case unknown
}

/// Turns the history into a standing. Pure, so it can be tested without the App Store.
public enum SupportStandingResolver {
    /// - Parameter tipsUnlock: whether a tip alone makes someone a supporter (it does not: a tip
    ///   is a thank-you and unlocks nothing).
    public static func resolve(_ records: [SupportPurchaseRecord], now: Date,
                               tipsUnlock: Bool = false) -> SupportStanding {
        func earliest(_ id: String, live: (SupportPurchaseRecord) -> Bool) -> [SupportPurchaseRecord] {
            records.filter { $0.productID == id && !$0.isRevoked && live($0) }
        }
        let lifetime = earliest(SupportProductID.lifetime) { _ in true }
        if let since = lifetime.map(\.purchaseDate).min() {
            return .active(plan: .lifetime, since: since, renews: nil)
        }
        // Both subscriptions stand in one group: after a change the App Store may list both for a moment. The one that runs
        // longer names the plan, the first purchase of either the day it began.
        let running = [(SupportPlan.monthly, SupportProductID.monthly), (.yearly, SupportProductID.yearly)].flatMap { plan, id in
            earliest(id) { $0.isCurrentEntitlement || ($0.expirationDate.map { $0 > now } ?? false) }.map { (plan, $0) }
        }
        if let since = running.map(\.1.originalPurchaseDate).min(),
           let last = running.max(by: { ($0.1.expirationDate ?? .distantPast) < ($1.1.expirationDate ?? .distantPast) }) {
            return .active(plan: last.0, since: since, renews: last.1.expirationDate)
        }
        if tipsUnlock {
            let tips = records.filter { !$0.isRevoked && SupportProductID.plan(for: $0.productID) == .tip }
            if let since = tips.map(\.purchaseDate).min() {
                return .active(plan: .tip, since: since, renews: nil)
            }
        }
        return records.contains { SupportProductID.plan(for: $0.productID) != nil } ? .ended : .unknown
    }
}
