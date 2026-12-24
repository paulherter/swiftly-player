import Foundation

/// **Who seeks when "Intro überspringen" is pressed: always exactly one.**
///
/// The core's answer to the press contains its own seek. A screen that also seeks sends the engine two jumps a few
/// milliseconds apart; the second throws the first away, and a paused picture stays on the old frame.
public enum OfferSkip: Equatable, Sendable {
    /// Watching together: the request goes to the group, the jump comes back from the server for everyone.
    case group
    /// The core plays: the press goes to it and the screen only moves its display.
    case core
    /// The old way: the screen seeks itself.
    case screen

    public init(inGroup: Bool, coreDecides: Bool) {
        self = inGroup ? .group : coreDecides ? .core : .screen
    }

    /// The press is handed to the core, which seeks.
    public var pressesCore: Bool { self == .core }
    /// The screen's own jump runs through to a seek (or the group's request).
    public var screenSeeks: Bool { self != .core }
}
