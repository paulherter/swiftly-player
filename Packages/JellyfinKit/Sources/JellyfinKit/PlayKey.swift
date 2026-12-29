import Foundation

/// **The Apple TV remote's Play/Pause key has two ways in**: as the key on the focused view and as a command of the system's
/// playback center. Measured (tvOS 26 simulator, 29.12.2026): while the film plays a press comes by the center, while it rests
/// by the key, each press once. On a device one press can come by both; two toggles cancel each other, the press seems to do
/// nothing and only the next one acts.
///
/// So the first half acts at once and only its twin is dropped: it came by the *other* way, and either at the same moment or as
/// a command for the state the key has just asked for. Every other press is one of its own, however fast.
///
/// "The same moment" goes by when the system delivered the command (the center calls on a thread of its own), not by when the
/// main thread got to it: a resume activates the audio session there and holds everything up.
///
/// Times in seconds, from any one clock.
public struct PlayKeyPresses: Sendable, Equatable {
    /// Two halves of one press are this close together; two presses by hand are not.
    public static let together = 0.12
    /// A command that asks for what the key has just asked for is the same press, up to this long after it.
    public static let echo = 1.0

    private struct Press: Sendable, Equatable { var at: Double; var until: Double }
    /// The last press by each way that has no twin yet; `until`: when the main thread was through with it.
    private var key: Press?
    private var center: Press?

    public init() {}

    /// The key arrived on the focused view. `true`: it acts.
    public mutating func key(at now: Double) -> Bool {
        if let twin = center, now - twin.until <= Self.together {
            center = nil
            return false
        }
        key = Press(at: now, until: now)
        center = nil
        return true
    }

    /// A command of the center. `true`: it acts. `delivered`: when the system handed it over. `asks`: play or pause as the
    /// system chose, `nil` for toggle. `plays`: what was asked for last.
    public mutating func center(delivered: Double, now: Double, asks: Bool?, plays: Bool) -> Bool {
        if let twin = key {
            let sameMoment = delivered - twin.at <= Self.together
            let echo = asks == plays && delivered - twin.at <= Self.echo
            if sameMoment || echo {
                key = nil
                return false
            }
        }
        center = Press(at: delivered, until: now)
        key = nil
        return true
    }

    /// The press that acted last is carried out: a twin that waited behind it on the main thread is measured from here.
    public mutating func done(at now: Double) {
        key?.until = now
        center?.until = now
    }
}

/// **What was asked for last, play or pause.** A press toggles this, not the engine's report: the report comes later, and
/// whoever toggles against the old state asks for what already holds, and the press is lost.
///
/// For a moment after a command, reports (the engine's and the half-second tick's) may still carry the state before it; they
/// change nothing here. After that they do: then the engine stopped or started by itself (the end, an interruption).
public struct PlayIntent: Sendable, Equatable {
    public static let settles = 1.0

    public private(set) var plays: Bool
    private var asked = -Double.infinity

    public init(plays: Bool = true) { self.plays = plays }

    public mutating func ask(plays: Bool, at now: Double) {
        self.plays = plays
        asked = now
    }

    /// The last command had its time: what the engine shows now is its own.
    public func settled(at now: Double) -> Bool { now - asked > Self.settles }

    public mutating func report(plays: Bool, at now: Double) {
        if settled(at: now) { self.plays = plays }
    }
}
