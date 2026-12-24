/// **Who asks for the next page when no tile does** (F-442). A tile of the last three rows asks as it appears, once. A list that is
/// taken over in place keeps its tiles on screen: none appears again, nobody asked, and the row of placeholders stood for good.
/// So the list remembers which tiles appeared last, and after such a takeover asks by itself.
public struct ListEnd: Equatable, Sendable {
    /// The tiles that appeared last, the newest at the end: about two screens, so someone back at the top is not at the end.
    private var recent: [String] = []
    private var columns = 1
    /// The list for which asking brought nothing: it is not asked again until it changes or is loaded anew.
    private var stuck: [String]?

    public init() {}

    public mutating func appeared(_ id: String, columns: Int) {
        self.columns = max(1, columns)
        recent.removeAll { $0 == id }
        recent.append(id)
        recent.removeFirst(max(0, recent.count - 6 * self.columns))
    }

    /// Whether a list just taken over in place asks for its next page: it is shorter than one page, or one of its last three
    /// rows was already shown.
    public mutating func asks(_ ids: [String], more: Bool, page: Int) -> Bool {
        if ids != stuck { stuck = nil }
        guard more, !ids.isEmpty, stuck == nil else { return false }
        return ids.count < page || !Set(ids.suffix(3 * columns)).isDisjoint(with: recent)
    }

    /// What asking brought. The same list again ends it, also when the server still counts more.
    public mutating func asked(_ before: [String], now: [String]) { stuck = before == now ? now : nil }

    public mutating func loadedAnew() { stuck = nil }
}
