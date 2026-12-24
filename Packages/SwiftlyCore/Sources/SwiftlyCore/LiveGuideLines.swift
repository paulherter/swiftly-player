/// One row of the guide as it is drawn: its own programmes and its own channel, as values. A view that keeps only a row number
/// reads the list again when it is drawn once more, and the list may have got shorter by then (a group was chosen): the app crashed.
public struct LiveGuideLine: Equatable, Identifiable, Sendable {
    public let index: Int
    public let row: LiveGuideRow
    /// `nil` while the channel list does not have this channel: the row then stays without a name, never with a neighbour's.
    public let channel: LiveChannelRow?
    public var id: Int { index }

    public init(index: Int, row: LiveGuideRow, channel: LiveChannelRow?) {
        self.index = index
        self.row = row
        self.channel = channel
    }
}

/// The guide's rows in `range` (cut to the rows there are), each with the channel of its own id. The guide and the channel list may
/// differ in length and order, so a channel is never taken by its place.
public func liveGuideLines(_ rows: [LiveGuideRow], in range: Range<Int>, channels: [String: LiveChannelRow]) -> [LiveGuideLine] {
    range.clamped(to: rows.indices).map { LiveGuideLine(index: $0, row: rows[$0], channel: channels[rows[$0].channelId]) }
}

/// The channel column beside the guide's rows: the rows' own channels in the rows' order (`nil` keeps an empty place), then the
/// channels the guide has no row for. Before the guide answered these are all channels.
public func liveGuideColumn(_ rows: [LiveGuideRow], list: [LiveChannelRow], channels: [String: LiveChannelRow]) -> [LiveChannelRow?] {
    let inGuide = Set(rows.map(\.channelId))
    var column: [LiveChannelRow?] = rows.map { channels[$0.channelId] }
    for row in list where !inGuide.contains(row.channel.id) { column.append(row) }
    return column
}

/// Where a row drawn as `index` stands now: still there, moved with its channel, or gone (`nil`).
public func liveGuidePlace(of channelId: String, drawnAt index: Int, in rows: [LiveGuideRow]) -> Int? {
    if rows.indices.contains(index), rows[index].channelId == channelId { return index }
    return rows.firstIndex { $0.channelId == channelId }
}

/// Whether the rows glide to their new top row. Not from a place the list no longer has: it got shorter, and the few rows left would
/// fly in over a hundred empty ones.
public func liveGuideGlides(from top: Double, rows: Int) -> Bool { top < Double(rows) }

/// Where a scrolled list has to go after its content got shorter: the new end when it stands past it (the top when everything fits),
/// `nil` when it may stay. All values as `ScrollGeometry` gives them: `offset` is minus `top` at rest, `container` is the room between the
/// insets. Only a shorter content asks: a finger pulling past the end or a late header is not this rule's business.
public func scrollInside(offset: Double, top: Double, container: Double, from old: Double, to new: Double) -> Double? {
    guard new < old - 0.5 else { return nil }
    let end = max(0, new - container) - top
    return offset > end + 0.5 ? end : nil
}

/// Which stretches of the day (`from` to `to`, in points, in order) are drawn while the visible left edge is in the stretch `bucket` of
/// `span` points and the screen shows `width`: everything on screen wherever the edge stands in it, and one `span` more on each side.
/// Each is then placed at its own time. A lazy stack placed them after the ones before it, and guessed the widths it had never drawn: a
/// row that came in while the guide stood at 14:00 showed its programmes minutes beside their time (F-370).
public func liveGuideDrawn(_ stretches: [(from: Double, to: Double)], bucket: Int, span: Double, width: Double) -> [Int] {
    let low = Double(bucket - 1) * span, high = Double(bucket + 2) * span + width
    return stretches.indices.filter { stretches[$0].to > low && stretches[$0].from < high }
}

/// How wide the name of a running tile with little left may be: what shows of the tile at rest or `visible` now, the larger; 0 where
/// too little for words. The same rule as Android's `guideShortBox` and the desktop's `short_box`.
public func liveGuideShortBox(width: Double, restVisible: Double, visible: Double) -> Double {
    let box = min(width - 8, max(restVisible, visible) - 12)
    return box >= 40 ? box : 0
}
