import Foundation
import Testing
@testable import JellyfinKit

@Suite("Verwaltung: gleichzeitige Fragen und Kontowechsel")
@MainActor
struct InFlightAnswersTests {

    @Test("two concurrent loads both get the answer, asked once")
    func concurrentAskersShareOneQuestion() async {
        let answers = InFlightAnswers<Bool>()
        var asked = 0
        let ask: @MainActor () async -> Bool? = {
            asked += 1
            try? await Task.sleep(for: .milliseconds(50))
            return true
        }
        async let first = answers.answer("a", ask: ask)
        async let second = answers.answer("a", ask: ask)
        let both = await [first, second]
        #expect(both == [true, true])
        #expect(asked == 1)
        #expect(answers.cached("a") == true)
    }

    @Test("a missing answer is not remembered")
    func missingAnswerIsNotKept() async {
        let answers = InFlightAnswers<Bool>()
        #expect(await answers.answer("a", ask: { nil }) == nil)
        #expect(answers.cached("a") == nil)
        #expect(await answers.answer("a", ask: { true }) == true)
    }

    @Test("a result for an account that is no longer current is dropped")
    func staleResultIsDropped() {
        var scoped = AccountScoped<String>()
        let kept = scoped.store("old", for: "A", current: "A")
        #expect(kept)
        #expect(scoped.value(for: "A") == "old")
        let late = scoped.store("late", for: "A", current: "B")
        #expect(!late)
        #expect(scoped.value(for: "A") == "old")
        #expect(scoped.value(for: "B") == nil)
        scoped.reset(ifNot: "B")
        #expect(scoped.value(for: "A") == nil)
    }
}
