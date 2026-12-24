import Testing

@testable import SwiftlyCore

/// F-432: a download whose subtitles got no answer is asked for again until the server answers.
struct SubtitleDebtsTests {
    @Test func aSilentServerIsAskedAgainUntilItAnswers() {
        var debts = SubtitleDebts()
        #expect(!debts.wait(among: ["a", "b"]))
        debts.ended("a", silent: true)
        #expect(debts.wait(among: ["a", "b"]))
        debts.ended("b", silent: false)
        #expect(debts.wait(among: ["a", "b"]), "another title's answer settles nothing")
        debts.ended("a", silent: false)
        #expect(!debts.wait(among: ["a", "b"]))
    }

    @Test func aRemovedTitleWaitsForNothing() {
        var debts = SubtitleDebts()
        debts.ended("a", silent: true)
        #expect(!debts.wait(among: ["b"]))
        #expect(!debts.wait(among: []))
    }
}
