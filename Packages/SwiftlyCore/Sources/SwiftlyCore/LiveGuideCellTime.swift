import Foundation

extension LiveGuideCell {
    /// "Noch 12 Min." of `row`, only when the row speaks about the programme of this cell.
    ///
    /// The guide's cells and the channel rows come from two parts of the core with a clock of their own. When one programme
    /// ends and the next begins, one of them is a moment ahead, and the ended programme showed the time left of the new one.
    /// Then, and for a channel whose now/next has not been loaded, the cell answers with the time left the guide itself knows;
    /// `nil` without one: the caller shows the cell's own start time.
    public func remainingText(from row: LiveChannelRow?) -> String? {
        guard airing else { return nil }
        guard let row, let now = row.now else { return remainingText }
        // By time, not by equality: a cell is cut at the edge of the guide's window and may take in a hole of up to a minute.
        let shared = min(end, now.end) - max(start, now.start)
        return shared > 60_000 ? row.remainingText ?? remainingText : remainingText
    }
}
