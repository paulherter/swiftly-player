import Foundation

/// **Downloads whose subtitles got no answer** (F-432). The core keeps such a title marked and fetches again when it is asked
/// to catch up; this says whether asking again by itself makes sense: only while a server was silent, not when it answered
/// without the file.
public struct SubtitleDebts: Sendable, Equatable {
    private var silent: Set<String> = []

    public init() {}

    /// A fetch for `id` ended; `silent`: at least one request got no answer.
    public mutating func ended(_ id: String, silent: Bool) {
        if silent { self.silent.insert(id) } else { self.silent.remove(id) }
    }

    /// One of the titles still on the device waits for its server.
    public func wait(among ids: some Sequence<String>) -> Bool { ids.contains(where: silent.contains) }
}
