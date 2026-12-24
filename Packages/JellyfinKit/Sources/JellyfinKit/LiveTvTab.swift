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
