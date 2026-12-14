import Foundation

/// Whether "Wer schaut?" opens at launch. The one setting `askProfileAtLaunch` (a `UserDefaults` bool, unset means on)
/// switches the rule; with it on, every cold start asks as soon as there is more than one profile, like Apple TV, until
/// "Nicht mehr fragen" turns it off (06.12.). Pure, so the decision is testable without a view.
public enum AskAtLaunchRule {
    public static let key = "askProfileAtLaunch"
    /// When each profile last started playback here: account id → seconds since 1970.
    static let watchedKey = "askProfileWatched"
    /// When the app last went to the background, seconds since 1970.
    static let closedKey = "askProfileClosedAt"

    /// Which rule last wrote the setting. Below 2 the switch may still be off from the old sheet: turned on once.
    static let ruleKey = "askProfileRule"
    static let rule = 2

    public static func isOn(_ defaults: UserDefaults = .standard) -> Bool {
        defaults.object(forKey: key) == nil ? true : defaults.bool(forKey: key)
    }

    public static func set(_ on: Bool, _ defaults: UserDefaults = .standard) {
        defaults.set(on, forKey: key)
        defaults.set(rule, forKey: ruleKey)
    }

    /// A profile started playback on this device.
    public static func noteWatched(account: String, now: Date = Date(), _ defaults: UserDefaults = .standard) {
        var seen = defaults.dictionary(forKey: watchedKey) as? [String: Double] ?? [:]
        seen[account] = now.timeIntervalSince1970
        defaults.set(seen, forKey: watchedKey)
    }

    /// The app went to the background.
    public static func noteClosed(now: Date = Date(), _ defaults: UserDefaults = .standard) {
        defaults.set(now.timeIntervalSince1970, forKey: closedKey)
    }

    /// How many people the signed-in accounts are: the same name on two servers is one person, so one person with two
    /// servers is never asked (06.12.); servers are switched in Profile.
    public static func people(names: [String]) -> Int {
        Set(names.map { $0.trimmingCharacters(in: .whitespaces).lowercased() }).count
    }

    public static func asks(accounts: Int, now: Date = Date(), defaults: UserDefaults = .standard) -> Bool {
        if defaults.integer(forKey: ruleKey) < rule {
            // Written, not removed: an unset key falls through to other preference domains, which may still hold
            // an old "off".
            defaults.set(true, forKey: key)
            defaults.set(rule, forKey: ruleKey)
        }
        return accounts > 1 && isOn(defaults)
    }
}
