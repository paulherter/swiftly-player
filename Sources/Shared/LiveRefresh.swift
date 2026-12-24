import Foundation

/// Several core parts moving at once make one refresh: only the first mark of a burst starts it.
struct LiveRefreshBurst: Equatable {
    private var queued = false

    /// `true` when the caller has to start the refresh.
    mutating func mark() -> Bool {
        defer { queued = true }
        return !queued
    }
    /// The refresh starts now; a change from here on begins a new burst.
    mutating func clear() { queued = false }
}

/// Whether the guide's rows have to be read again: the guide moved since the last read, or the channel rows did (their order and
/// their programmes come from the channel list).
struct LiveGuideRead: Equatable {
    private var seen: UInt64?

    mutating func needed(version: UInt64, rowsChanged: Bool) -> Bool {
        defer { seen = version }
        return rowsChanged || seen != version
    }

    /// The guide's rows when they have to be read again, else `nil`. The core moves on its own threads, so the version is taken
    /// before the number of channels: a list that arrives between the two is read twice. The other way round its version was
    /// noted with the old number, and the grid stayed empty or short until the guide moved again (F-47).
    mutating func rows<Row>(version: () -> UInt64, count: () -> UInt32, rowsChanged: Bool, read: (UInt32) -> [Row]) -> [Row]? {
        guard needed(version: version(), rowsChanged: rowsChanged) else { return nil }
        return read(count())
    }
}

/// The visible rows plus a few on each side so a scroll can reuse the programme data.
func liveChannelViewport(rows: [UInt32], total: UInt32) -> Range<UInt32>? {
    guard let first = rows.min(), let last = rows.max(), last < total else { return nil }
    let padding: UInt32 = 4
    let start = first - min(first, padding)
    let end = last + 1 + min(total - last - 1, padding)
    return start..<end
}

/// The rows of a grid on screen, from how far it is scrolled (`top`, 0 at rest) and its visible height. In steps of eight rows, so
/// scrolling reports now and then instead of at every row.
func liveGridViewport(top: Double, height: Double, pitch: Double, total: Int) -> Range<UInt32>? {
    guard total > 0, pitch > 0, height > 0 else { return nil }
    let step = 8
    let first = min(max(0, Int((top / pitch).rounded(.down))), total - 1) / step * step
    let end = min(total, first + step + Int((height / pitch).rounded(.up)))
    return UInt32(first)..<UInt32(end)
}

/// What the grid tells the store about its rows. A scroll view speaks up only when its value changes, so the value also holds what
/// makes the store forget the rows: the grid coming on screen again (another page reported its own) and another group. Claiming the first
/// rows at those moments left the rows of a grid that stood further down without programmes (SP-176).
struct LiveGridReport: Equatable {
    var rows: Range<UInt32>?
    var visit: Int
    var group: String
}

/// The hidden channels of a live model that is already open (`liveVersteckt`). The core is given them once, when the model is made;
/// a list that arrives from another device later is laid over it channel by channel (F-415). The core knows only the channels of
/// a loaded list, so the others wait here until it is there. The stored list is the one that arrived and is not written again.
struct LiveHiddenList {
    private var core: Set<String>
    private var waiting: [String: Bool] = [:]
    init(_ stored: [String]) { core = Set(stored) }

    /// A list from another device. Channels the server itself hides are not in either list and stay as they are.
    mutating func arrived(_ list: [String]) {
        let next = Set(list)
        waiting = [:]
        for id in next.subtracting(core) { waiting[id] = true }
        for id in core.subtracting(next) { waiting[id] = false }
    }
    var isWaiting: Bool { !waiting.isEmpty }
    /// What the core can be told now.
    mutating func due(known: Set<String>) -> [(id: String, hidden: Bool)] {
        let now = waiting.filter { known.contains($0.key) }
        for id in now.keys { waiting[id] = nil }
        return now.sorted { $0.key < $1.key }.map { (id: $0.key, hidden: $0.value) }
    }
    /// The core's own list after an intent; the answer is what to store: with the channels that still wait.
    mutating func saved(_ ids: [String]) -> [String] {
        core = Set(ids)
        return core.filter { waiting[$0] != false }.union(waiting.filter(\.value).keys).sorted()
    }
}
