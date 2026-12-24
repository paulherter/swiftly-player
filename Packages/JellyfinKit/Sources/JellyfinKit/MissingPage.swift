/// **The next page of a list did not come** (F-355). The titles stand, so nothing else on the page says that the server is away:
/// without this note nobody asked for that page again. It stays through a refresh of the list and through tries that bring
/// nothing, and ends only when the list goes on.
public struct MissingPage: Equatable, Sendable {
    public private(set) var isMissing = false

    public init() {}

    /// What asking for the next page brought: it failed, or the list grew (or ended).
    public mutating func asked(failed: Bool, wentOn: Bool) {
        if failed { isMissing = true } else if wentOn { isMissing = false }
    }
}
