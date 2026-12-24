import Foundation

/// **One click on the edge of a first-generation Siri Remote arrives twice**: as a press with its place on the surface
/// (GameController) and as a tap on the focused view (SwiftUI), in no fixed order. This remembers the press until its tap
/// has come, so that the tap is not taken for the middle button.
///
/// The tap can be late when the controls are animating, so the wait is long; it ends with the first tap or the next press,
/// so that a middle press of another remote right after it still counts.
public struct EdgeClick: Sendable {
    /// How long after the release a tap still belongs to the press.
    public static let wait: TimeInterval = 1.5

    /// The edge under the finger right now: -1 left, 1 right.
    public private(set) var held: Int?
    private var awaitsTap = false
    private var released: Date?

    public init() {}

    /// A press begins; `edge` is `nil` in the middle or on any other remote.
    public mutating func pressed(_ edge: Int?) {
        held = edge
        awaitsTap = edge != nil
        released = nil
    }

    /// The press ends; returns its edge.
    public mutating func released(at now: Date) -> Int? {
        defer { held = nil }
        if held != nil { released = now }
        return held
    }

    /// Whether this tap is the second report of an edge press. Answers yes once per press.
    public mutating func takeTap(at now: Date) -> Bool {
        guard awaitsTap else { return false }
        awaitsTap = false
        guard let released else { return true }
        return now.timeIntervalSince(released) <= Self.wait
    }
}
