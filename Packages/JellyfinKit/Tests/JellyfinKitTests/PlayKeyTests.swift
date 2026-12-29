import Testing
@testable import JellyfinKit

/// The Play/Pause key of the Apple TV remote: every press acts once, by whichever way and however late its halves arrive.
struct PlayKeyTests {
    /// One arrival: the key when the main thread got to it, or a command of the center with the time it was delivered.
    /// `takes`: how long acting on it holds the main thread up.
    private enum Half { case key(Double, takes: Double = 0.01), center(Double, at: Double, asks: Bool?, takes: Double = 0.01) }

    /// Runs the arrivals through the same steps as the player; what plays after each of them.
    private func states(from start: Bool, _ halves: [Half]) -> [Bool] {
        var presses = PlayKeyPresses(), intent = PlayIntent(plays: start), seen: [Bool] = []
        for half in halves {
            let acts: Bool, now: Double, takes: Double
            switch half {
            case let .key(at, length): (now, takes) = (at, length); acts = presses.key(at: at)
            case let .center(delivered, at, asks, length):
                (now, takes) = (at, length)
                acts = presses.center(delivered: delivered, now: at, asks: asks, plays: intent.plays)
            }
            if acts { intent.ask(plays: !intent.plays, at: now); presses.done(at: now + takes) }
            seen.append(intent.plays)
        }
        return seen
    }

    @Test func bothHalvesOfAPressToggleOnce() {
        #expect(states(from: true, [.center(10, at: 10.01, asks: false), .key(10.05)]) == [false, false])
        #expect(states(from: false, [.key(10), .center(10.01, at: 10.02, asks: true)]) == [true, true])
        #expect(states(from: false, [.key(10), .center(10.05, at: 10.06, asks: nil)]) == [true, true])
    }

    /// A resume holds the main thread up (audio session): the other half gets there long after the first.
    @Test func aHeldUpMainThreadTakesNoPressBack() {
        #expect(states(from: false, [.key(10, takes: 0.8), .center(10.02, at: 10.81, asks: nil)]) == [true, true])
        #expect(states(from: false, [.center(10, at: 10.01, asks: true, takes: 0.8), .key(10.82)]) == [true, true])
        // The main thread was busy before the press; both halves stood behind it.
        #expect(states(from: false, [.key(10.7), .center(10, at: 10.72, asks: nil)]) == [true, true])
    }

    /// The film resumed by the key, and half a second later the center asks for "play" as well: the same press.
    @Test func theEchoOfAPressDoesNotTakeItBack() {
        #expect(states(from: false, [.key(10), .center(10.5, at: 10.51, asks: true)]) == [true, true])
        #expect(states(from: true, [.key(10), .center(10.5, at: 10.51, asks: false)]) == [false, false])
    }

    /// As measured: resting by the key, playing by the center. The old window dropped the second one.
    @Test func fastPressesByBothWaysAllAct() {
        #expect(states(from: false, [.key(10), .center(10.2, at: 10.2, asks: false), .key(10.4), .center(10.6, at: 10.6, asks: false)])
            == [true, false, true, false])
        #expect(states(from: true, [.key(10), .key(10.2), .key(10.4)]) == [false, true, false])
    }

    /// The system lags with what it was told: a command for the state that already holds is still a press.
    @Test func aStaleCommandStillChangesTheState() {
        #expect(states(from: true, [.center(10, at: 10, asks: true)]) == [false])
        #expect(states(from: false, [.key(10), .center(12, at: 12, asks: true)]) == [true, false])
    }

    @Test func oneTwinPerPress() {
        #expect(states(from: false, [.key(10), .center(10.01, at: 10.01, asks: nil), .center(10.1, at: 10.1, asks: false)]) == [true, true, false])
    }

    /// The half-second tick reads the state before the command: the next press must still ask for the opposite of the first.
    @Test func aLateReportDoesNotTurnTheNextPressRound() {
        var intent = PlayIntent()
        intent.ask(plays: false, at: 10)
        intent.report(plays: true, at: 10.01)
        #expect(!intent.plays)
        #expect(!intent.settled(at: 10.5))
        intent.ask(plays: true, at: 10.6)
        intent.report(plays: false, at: 10.61)
        #expect(intent.plays)
    }

    /// Later it is the engine's own doing (the end, an interruption).
    @Test func theEngineStoppingByItselfCounts() {
        var intent = PlayIntent()
        intent.ask(plays: true, at: 10)
        intent.report(plays: false, at: 40)
        #expect(!intent.plays)
    }
}
