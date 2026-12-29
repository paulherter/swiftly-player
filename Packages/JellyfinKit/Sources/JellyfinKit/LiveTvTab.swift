/// **Whose Live TV the bar shows while an account arrives** (F-268). The new account's picture is in the bar about a second before
/// the account really changes (``AccountSwitchCurve/change``). In that second the bar must not offer what only the account before
/// may see.
public enum LiveTvTab {
    /// `active`: the tab of the account in use. `arriving`: the account whose picture is on its way, if any. `known`: whether an
    /// account is known to have Live TV; one that was never asked has none.
    public static func shows(active: Bool, account: String?, arriving: String?, known: (String) -> Bool) -> Bool {
        guard let arriving, arriving != account else { return active }
        return known(arriving)
    }
}

/// **The open section's tab went away** (Apple TV): switched off in the settings, or the server offers it no more. The section gives
/// way to Start, but not under an open page: the switch itself stands on one, and the settings closed under the press (F-575).
public struct ClosingTab: Equatable, Sendable {
    /// The tab was there while its section was open, and is not any more.
    public private(set) var isGone = false

    public init() {}

    /// Whether the tab is shown changed. Only one that was there can go: a page freshly made starts without its tab, and a jump to it
    /// must not be undone.
    public mutating func changed(from was: Bool?, to shown: Bool?, open: Bool) {
        if shown == true { isGone = false } else if was == true { isGone = open }
    }

    /// Another section is in front.
    public mutating func left() { isGone = false }

    /// `isRoot`: no page is open above the section.
    public func givesWay(isRoot: Bool) -> Bool { isGone && isRoot }
}
