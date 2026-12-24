import Foundation
import Testing

@testable import SwiftlyCore

/// Apple TV: "Sender bearbeiten" opened from the settings before Live TV was ever open stayed empty for good (F-222).
@Suite struct LiveEditShowsTests {
    private let none = LivePageNotice(kind: .noChannels, title: "Keine Sender", text: "", action: .refresh, actionLabel: "Aktualisieren", actionQuiet: true)

    @Test func anEmptyListAlwaysSaysWhy() {
        #expect(liveEditShows(.loading, hasChannels: false) == .loading)
        #expect(liveEditShows(.empty(notice: none), hasChannels: false) == .empty(none))
        #expect(liveEditShows(.offline(trouble: LivePageTrouble(kind: .unreachable, text: "")), hasChannels: false) == .failed(.unreachable))
        #expect(liveEditShows(.error(trouble: LivePageTrouble(kind: .server, text: "")), hasChannels: false) == .failed(.server))
    }

    @Test func knownChannelsStay() {
        #expect(liveEditShows(.error(trouble: LivePageTrouble(kind: .server, text: "")), hasChannels: true) == .channels)
        #expect(liveEditShows(.loading, hasChannels: true) == .channels)
    }

    /// The page asks for the list itself: nothing before it has to.
    @Test func thePageLoadsTheList() throws {
        var root = URL(fileURLWithPath: #filePath)
        for _ in 0..<5 { root.deleteLastPathComponent() }
        let source = try String(contentsOf: root.appendingPathComponent("Sources/tvOS/TVLiveGuide.swift"), encoding: .utf8)
        let page = try #require(source.components(separatedBy: "struct TVLiveEditPage: View {").last?.components(separatedBy: "\n}\n").first)
        #expect(page.contains("live.edit(true)"))
        #expect(page.contains("live.edit(false)"))
    }
}
