import Foundation

extension AccountsModel {
    /// The address the core kept for a server kind that needs a new sign-in, as the `URL` the sign-in form is preset
    /// with; `nil` when the core knows none (an unreadable entry, or nothing refused). The core decides; this only
    /// turns its text into a `URL`.
    public func signInURL(for kind: ServerKind) -> URL? {
        guard let hint = signInHint(kind: kind), !hint.serverUrl.isEmpty else { return nil }
        return URL(string: hint.serverUrl)
    }
}
