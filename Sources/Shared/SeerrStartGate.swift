import Foundation

/// Holds the Seerr requests of a start back until the silent move to https is decided (`SeerrModel.lookUp`), so the first ones do not
/// still go to the http address, however long that takes. Only what calls ``wait()`` waits; without a move nothing does.
@MainActor
final class SeerrStartGate {
    /// A move is needed at this start: the Start page does not hold its other rows back for Seerr.
    private(set) var used = false
    private var closed = false { didSet { Self.deciding = closed } }
    /// For the one caller that only has a hub (`SeerrTitleWarm`): it leaves its early read out meanwhile.
    private(set) static var deciding = false
    private var round = 0
    private var waiting: [CheckedContinuation<Void, Never>] = []

    /// Closed from now on, until ``end(_:)`` of this round.
    func begin() -> Int {
        round += 1
        closed = true
        used = true
        return round
    }

    /// The round is decided; a newer one stays closed.
    func end(_ mine: Int) {
        if mine == round { open() }
    }

    /// This start (or the account switched to) has nothing to decide.
    func skip() {
        round += 1
        used = false
        open()
    }

    private func open() {
        closed = false
        let all = waiting
        waiting = []
        all.forEach { $0.resume() }
    }

    func wait() async {
        guard closed else { return }
        await withCheckedContinuation { waiting.append($0) }
    }
}
