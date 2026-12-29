import Foundation

/// How long a control link was gone, and whether messages may have been missed so that the lists must load again.
///
/// The same rule and the same numbers as `LinkAbsence` in the Rust core (`swiftly-sync/src/remote.rs`): change both or none.
/// Pure: the caller passes both clocks in seconds, `awake` (stands still while the device sleeps) and `wall` (counts the sleep).
struct LinkAbsence: Sendable {
    /// `REFRESH_AFTER_OUTAGE`: a shorter drop missed nothing worth a refresh.
    static let refreshAfter: Double = 5
    /// `KEEP_ALIVE_INTERVAL`.
    static let keepAlive: Double = 30
    /// `SEND_LIMIT`.
    static let sendLimit: Double = 20

    /// The first loss of a series of failed reconnects, on the awake clock.
    private var lostSince: Double?
    /// When the link was last known to be alive, on the wall clock.
    private var aliveAt: Double?

    /// The link ended, or a reconnect failed.
    mutating func lost(awake: Double) {
        if lostSince == nil { lostSince = awake }
    }

    /// A keep-alive of ours went out. It counts only when it was on time: after a longer gap the device slept.
    mutating func keptUp(wall: Double) {
        if let before = aliveAt, wall - before <= Self.keepAlive + Self.sendLimit { aliveAt = wall }
    }

    /// A message came in; `again` says it is the first one after a loss. `true`: the lists must load again. The longer of two
    /// measures counts: the time since the loss was noticed, and the silence before this message less one keep-alive interval.
    mutating func received(awake: Double, wall: Double, again: Bool) -> Bool {
        let before = aliveAt
        aliveAt = wall
        guard again else { return false }
        let noticed = lostSince.map { awake - $0 }
        lostSince = nil
        let silent = before.map { wall - $0 - Self.keepAlive }
        if noticed == nil, silent == nil { return true }
        return max(noticed ?? 0, silent ?? 0) >= Self.refreshAfter
    }
}
