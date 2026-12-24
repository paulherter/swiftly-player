import Foundation
import Testing

@testable import SwiftlyCore

/// Apple TV, 22.12. at 14:00: the cell of the programme that had just ended (13:30 to 14:00) said "Noch 30 Min.", the time left of
/// the next one. A cell takes the time left only from a row that shows the same programme.
@Suite struct LiveGuideCellTimeTests {
    private static let minute: Int64 = 60_000

    /// Times in minutes.
    private func cell(_ start: Int64, _ end: Int64, airing: Bool = true, own: String? = nil) -> LiveGuideCell {
        LiveGuideCell(start: start * Self.minute, end: end * Self.minute, startMin: 0, endMin: UInt32(end - start),
                      kind: .program(id: "p"), title: "Feature 13", clippedStart: false, clippedEnd: false, airing: airing,
                      label: "", startText: "13:30", remainingText: own)
    }

    private func row(_ start: Int64, _ end: Int64, _ left: String) -> LiveChannelRow {
        let now = LiveProgramCard(title: "Feature", start: start * Self.minute, end: end * Self.minute, episodeTitle: nil,
                                  episodeLabel: nil, flags: [], rating: nil)
        return LiveChannelRow(channel: LiveChannelCard(id: "c", number: "160", name: "Sender", logo: nil, initials: "S", hue: 0, favourite: false),
                              now: now, next: nil, progress: nil, label: "", remainingText: left, afterText: nil)
    }

    @Test func theSameProgrammeShowsItsTimeLeft() {
        #expect(cell(30, 60).remainingText(from: row(30, 60, "Noch 12 Min.")) == "Noch 12 Min.")
    }

    @Test func anEndedProgrammeNeverShowsTheTimeLeftOfTheNextOne() {
        // The rows are ahead: they already speak about 14:00 to 14:30.
        #expect(cell(30, 60).remainingText(from: row(60, 90, "Noch 30 Min.")) == nil)
    }

    @Test func aNewProgrammeNeverShowsTheTimeLeftOfTheOldOne() {
        // The guide is ahead.
        #expect(cell(60, 90).remainingText(from: row(30, 60, "Noch 1 Min.")) == nil)
    }

    @Test func aCellCutAtTheWindowOrTakingInAShortHoleStillMatches() {
        #expect(cell(45, 60).remainingText(from: row(0, 60, "Noch 12 Min.")) == "Noch 12 Min.")
        #expect(cell(30, 61).remainingText(from: row(30, 60, "Noch 12 Min.")) == "Noch 12 Min.")
        #expect(cell(30, 61).remainingText(from: row(60, 90, "Noch 30 Min.")) == nil)
    }

    @Test func aLaterProgrammeAndAMissingRowHaveNoTimeLeft() {
        #expect(cell(30, 60, airing: false).remainingText(from: row(30, 60, "Noch 12 Min.")) == nil)
        #expect(cell(30, 60).remainingText(from: nil) == nil)
    }

    /// F-250: from channel 107 on no now/next was loaded, and the running programmes showed their start time.
    @Test func aRunningProgrammeWithoutALoadedRowShowsTheTimeLeftOfTheGuide() {
        #expect(cell(30, 60, own: "Noch 12 Min.").remainingText(from: nil) == "Noch 12 Min.")
        #expect(cell(30, 60, own: "Noch 1 Min.").remainingText(from: row(60, 90, "Noch 30 Min.")) == "Noch 1 Min.")
        #expect(cell(30, 60, airing: false, own: "Noch 12 Min.").remainingText(from: nil) == nil)
    }

    /// The three guides ask the cell; none takes the row's text on its own.
    @Test(arguments: ["Sources/tvOS/TVLiveGuide.swift", "Sources/macOS/MacLiveTv.swift", "Sources/iOS/LiveGuideGrid.swift"])
    func theGuidesAskTheCell(_ file: String) throws {
        var root = URL(fileURLWithPath: #filePath)
        for _ in 0..<5 { root.deleteLastPathComponent() }
        let source = try String(contentsOf: root.appendingPathComponent(file), encoding: .utf8)
        #expect(source.contains("cell.remainingText(from:"))
        #expect(!source.contains("cell.airing ? channel?.remainingText"))
        #expect(!source.contains("if cell.airing { return"))
    }
}
