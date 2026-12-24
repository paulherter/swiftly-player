import Foundation
import Testing

@testable import SwiftlyCore

/// Apple TV, 23.12.: about 300 channels, group "Favoriten" with 2 chosen, the app was gone. A row was drawn once more with its old
/// number after the list had got shorter.
@Suite struct LiveGuideLinesTests {
    private func guide(_ ids: [String]) -> [LiveGuideRow] {
        ids.enumerated().map { LiveGuideRow(channelId: $1, index: UInt32($0), cells: [], loaded: true) }
    }

    private func list(_ ids: [String]) -> [LiveChannelRow] {
        ids.map {
            LiveChannelRow(channel: LiveChannelCard(id: $0, number: "1", name: "Sender \($0)", logo: nil, initials: "S", hue: 0, favourite: false),
                           now: nil, next: nil, progress: nil, label: "", remainingText: nil, afterText: nil)
        }
    }

    private func byId(_ rows: [LiveChannelRow]) -> [String: LiveChannelRow] {
        Dictionary(rows.map { ($0.channel.id, $0) }, uniquingKeysWith: { first, _ in first })
    }

    @Test func rowsPastTheEndOfAShorterListAreLeftOut() {
        let two = list(["a", "b"])
        #expect(liveGuideLines(guide(["a", "b"]), in: 250..<262, channels: byId(two)).isEmpty)
        #expect(liveGuideLines(guide(["a", "b"]), in: 0..<262, channels: byId(two)).map(\.index) == [0, 1])
        #expect(liveGuideLines([], in: 0..<12, channels: [:]).isEmpty)
    }

    @Test func aRowNeverShowsAnotherChannelsName() {
        // The guide still has the long list, the channel list is the short one already, in its own order.
        let lines = liveGuideLines(guide(["a", "b", "c"]), in: 0..<3, channels: byId(list(["c", "a"])))
        #expect(lines.map { $0.channel?.channel.name } == ["Sender a", nil, "Sender c"])
    }

    @Test func theChannelColumnFollowsTheRows() {
        let short = list(["c", "a"])
        #expect(liveGuideColumn(guide(["a", "b", "c"]), list: short, channels: byId(short)).map { $0?.channel.id } == ["a", nil, "c"])
        // No guide yet: every channel. A channel without a guide row comes after the rows.
        #expect(liveGuideColumn([], list: short, channels: byId(short)).map { $0?.channel.id } == ["c", "a"])
        #expect(liveGuideColumn(guide(["a"]), list: short, channels: byId(short)).map { $0?.channel.id } == ["a", "c"])
    }

    @Test func aHeldRowIsFoundByItsChannel() {
        #expect(liveGuidePlace(of: "b", drawnAt: 1, in: guide(["a", "b"])) == 1)
        #expect(liveGuidePlace(of: "b", drawnAt: 250, in: guide(["a", "b"])) == 1)
        #expect(liveGuidePlace(of: "c", drawnAt: 1, in: guide(["a", "b"])) == nil)
        #expect(liveGuidePlace(of: "c", drawnAt: 250, in: []) == nil)
    }

    @Test func theRowsJumpWhenTheirOldTopIsGone() {
        #expect(!liveGuideGlides(from: 250, rows: 2))
        #expect(liveGuideGlides(from: 3, rows: 300))
        #expect(!liveGuideGlides(from: 0, rows: 0))
    }

    /// The guides' views hold their rows as values: none reads the live list by a row number while it is drawn.
    @Test(arguments: ["Sources/tvOS/TVLiveGuide.swift", "Sources/iOS/LiveGuideGrid.swift"])
    func noGuideReadsTheListByNumber(_ file: String) throws {
        var root = URL(fileURLWithPath: #filePath)
        for _ in 0..<5 { root.deleteLastPathComponent() }
        let source = try String(contentsOf: root.appendingPathComponent(file), encoding: .utf8)
        #expect(source.contains("liveGuideLines("))
        for list in ["live.guideRows[index]", "live.channelRows[", "store.guideRows[", "store.channelRows["] {
            #expect(!source.contains(list), "\(file) reads \(list)")
        }
    }
}

/// Mac and iPad, 23.12. (F-366): the guide scrolled far down, "Favoriten" with 2 channels chosen, the page stayed empty: it still stood where
/// the long list had been. Rows of 78 pt under a ruler of 40, a page header of 156 and 34 below.
@Suite struct ScrollInsideTests {
    private func height(_ rows: Int) -> Double { 40 + Double(rows) * 78 }

    @Test func aListPastItsNewEndGoesToTheTopWhenEverythingFits() {
        #expect(scrollInside(offset: 9_000, top: 156, container: 684, from: height(300), to: height(2)) == -156)
    }

    @Test func aLongerRestEndsAtItsLastRow() {
        #expect(scrollInside(offset: 9_000, top: 156, container: 684, from: height(300), to: height(50)) == height(50) - 684 - 156)
    }

    @Test func aPlaceThatStillExistsStays() {
        #expect(scrollInside(offset: 500, top: 156, container: 684, from: height(300), to: height(299)) == nil)
        #expect(scrollInside(offset: -156, top: 156, container: 684, from: height(300), to: height(2)) == nil)
    }

    @Test func onlyAShorterContentAsks() {
        // The finger pulls past the end, and rows arrive: neither is moved.
        #expect(scrollInside(offset: 9_000, top: 156, container: 684, from: height(50), to: height(50)) == nil)
        #expect(scrollInside(offset: 9_000, top: 156, container: 684, from: height(2), to: height(50)) == nil)
    }
}

/// iPad, 23.12. (F-370): the guide stood at 14:00, rows that came in anew had their programmes 11 minutes beside the ruler.
@Suite struct LiveGuideDrawnTests {
    /// Programmes of changing length over a day, 3.4 pt a minute.
    private var day: [(from: Double, to: Double)] {
        var at = 0.0, out: [(from: Double, to: Double)] = []
        let lengths: [Double] = [20, 40, 30, 5, 85]
        for minutes in (0..<40).map({ lengths[$0 % 5] }) {
            out.append((at, at + minutes * 3.4)); at += minutes * 3.4
        }
        return out
    }

    @Test func everythingOnScreenIsDrawnWhereverTheEdgeStands() {
        let all = day
        for edge in stride(from: 0.0, to: 4_000, by: 7) {
            let drawn = Set(liveGuideDrawn(all, bucket: Int(edge / 600), span: 600, width: 1_180))
            for i in all.indices where all[i].to > edge && all[i].from < edge + 1_180 { #expect(drawn.contains(i)) }
        }
    }

    @Test func theRestOfTheDayIsNotDrawn() {
        let drawn = liveGuideDrawn(day, bucket: 3, span: 600, width: 390)
        #expect(!drawn.contains(0))
        #expect(!drawn.contains(39))
        #expect(drawn == Array(drawn.first!...drawn.last!))
    }
}

/// iPad and Mac, 23.12. (the rest of F-343): scrolled back to the start of the half hour, a programme with 2 to 5 minutes left had an empty
/// tile. The numbers are those of Android's `GuideWordsTest`.
@Suite struct LiveGuideShortBoxTests {
    @Test func scrolledBackAShortRunningTileShowsItsName() {
        #expect(liveGuideShortBox(width: 176, restVisible: 38, visible: 38) == 0, "at rest there is no room for words")
        #expect(liveGuideShortBox(width: 176, restVisible: 38, visible: 180) == 168, "the whole tile shows")
        #expect(liveGuideShortBox(width: 176, restVisible: 38, visible: 90) == 78, "half of it shows")
        #expect(liveGuideShortBox(width: 176, restVisible: 56, visible: 20) == 44, "scrolled on, the name keeps its width")
    }
}
