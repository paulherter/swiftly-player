import Foundation
import Testing
@testable import JellyfinKit

/// A picture that stands on Apple TV: it stood without controls and without focus, and Menu left the app.
@Suite struct PlayerRestTests {
    private func shows(running: Bool = false, picture: Bool = true, menu: Bool = false, card: Bool = false,
                       switching: Bool = false, atEnd: Bool = false) -> Bool {
        PlayerRest.showsControls(running: running, pictureShown: picture, menuOpen: menu, cardShown: card,
                                 switching: switching, atEnd: atEnd)
    }

    @Test func focusNeverGoesToTheHiddenBar() {
        #expect(PlayerRest.home(controlsShown: false, cardShown: false) == .idle)
        #expect(PlayerRest.home(controlsShown: false, cardShown: true) == .offering)
        #expect(PlayerRest.home(controlsShown: true, cardShown: false) == .bar)
    }

    @Test func theControlsComeUpWhenThePictureStandsBeforeTheEnd() {
        #expect(shows())
        #expect(!shows(running: true))
        #expect(!shows(picture: false))
        #expect(!shows(menu: true))
        #expect(!shows(card: true))
        #expect(!shows(switching: true))
        // The end closes the player or hands over to the next episode: nothing comes up before that.
        #expect(!shows(atEnd: true))
    }

    /// Focus itself needs the running app; the source shows that the screen asks the rule.
    @Test func theScreenAsksTheRule() throws {
        var url = URL(fileURLWithPath: #filePath)
        for _ in 0..<5 { url.deleteLastPathComponent() }
        let source = try String(contentsOf: url.appendingPathComponent("Sources/tvOS/PlayerScreen.swift"), encoding: .utf8)
        let start = try #require(source.range(of: "// **Reclaim focus after pausing.**")).upperBound
        let end = try #require(source.range(of: "// The overlay follows the intended controls state", range: start..<source.endIndex)).lowerBound
        #expect(source[start..<end].contains("focusHome()"))
        #expect(!source[start..<end].contains("focus = .bar"))
    }
}
