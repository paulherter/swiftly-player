import Foundation

/// **The first page of the app as one state: the picker, or the sign-in of one kind with an address.**
///
/// The picker lists the accounts the core marked "needs sign-in" (Android shows the same rows under its picker). A tap on
/// such a row opens that kind's form with the address the core kept (u7-5), so "Neu anmelden" from an error page ends one tap
/// away from the filled-in form on every platform. Pure value so the transitions are tested in one place.
public struct FirstStartState: Equatable, Sendable {
    /// `nil` = the picker is showing.
    public private(set) var chosen: ServerKind?
    /// An address the page of `chosen` starts with: kept by the core, or found by the Emby page for Jellyfin.
    public private(set) var address: String?

    public init() {}

    /// A card of the picker.
    public mutating func pick(_ kind: ServerKind) {
        chosen = kind
        address = nil
    }

    /// A "needs sign-in" row: that kind's form, with the address the core kept (none when it kept none).
    public mutating func reopen(_ kind: ServerKind, address kept: URL?) {
        chosen = kind
        address = kept?.absoluteString
    }

    /// Emby recognised a Jellyfin server at `address`: the Jellyfin page starts with it.
    public mutating func useJellyfin(at found: String) {
        chosen = .jellyfin
        address = found
    }

    /// The arrow of a flow: back to the picker, nothing carried.
    public mutating func back() {
        chosen = nil
        address = nil
    }
}
