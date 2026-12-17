import Foundation
import os
import QuartzCore
import SwiftUI

// **The page content recedes while the big player opens - and only the content.**
//
// „Es müsste ja nur der Inhalt sein, zum Beispiel Profilbild und Suche müsste ja bleiben … Nur die Sachen, die
// müssten eigentlich ja kleiner werden, der Inhalt.“ The header (title, profile, search), the look's glow and the tab bar
// stand still; only the page's tiles and rows step back (scale + dim) under the player's fade, and come back as it leaves.
//
// One part for every app (Swiftly, Swiftly Music):
// 1. The player's presenter calls `SwiftlyPlayerPresentation.shared.setOpen(true/false)` when the player starts to open /
//    starts to close.
// 2. The app root calls `.swiftlyPlayerPresentationRoot()` once; it hands the animated progress down as the environment
//    value `swiftlyPlayerPresentationProgress` (a page may also set that value itself).
// 3. Each content container (the scroll view of a page, never its header, glow or bar) calls `.swiftlyRecedesForPlayer()`.
//
// Choreography: the player's fade is the lead; the content is support and moves *together* with it, on the same sheet
// spring, transform + opacity only. Header, glow and bar are static. Reduce Motion: no scale, the dim alone (a fade).

/// The pure mapping from presentation progress (0 = closed, 1 = open) to the content's scale and opacity.
public enum SwiftlyPlayerRecede {
    /// The content's scale with the player fully open.
    public static let openScale: CGFloat = 0.94
    /// The content's opacity with the player fully open.
    public static let openOpacity: Double = 0.55

    private static func clamped(_ progress: Double) -> Double { min(max(progress, 0), 1) }

    /// Scale for a progress; 1 at rest. With Reduce Motion the content never scales.
    public static func scale(progress: Double, reduceMotion: Bool) -> CGFloat {
        guard !reduceMotion else { return 1 }
        return 1 - (1 - openScale) * CGFloat(clamped(progress))
    }

    /// Opacity for a progress; 1 at rest (also with Reduce Motion: the dim is the cross-fade that stays).
    public static func opacity(progress: Double) -> Double {
        1 - (1 - openOpacity) * clamped(progress)
    }

    /// The spring the progress moves on: the sheet role (the player opens like a sheet), the short fade with Reduce Motion.
    public static func animation(reduceMotion: Bool) -> Animation {
        SwiftlyMotion.animation(.sheet, reduceMotion: reduceMotion)
    }
}

/// **Whether the big player is up**, as one animated value. Set by whoever presents the player.
@MainActor @Observable
public final class SwiftlyPlayerPresentation {
    public static let shared = SwiftlyPlayerPresentation()
    private init() {}

    /// 0 = closed, 1 = open; changes only inside `setOpen`, which animates it.
    public private(set) var progress: Double = 0

    /// The player starts to open (`true`) or to close (`false`).
    public func setOpen(_ open: Bool, reduceMotion: Bool = false) {
        let target: Double = open ? 1 : 0
        guard progress != target else { return }
        SwiftlyRecedeLog.write("set open=\(open)")
        withAnimation(SwiftlyPlayerRecede.animation(reduceMotion: reduceMotion)) { progress = target }
    }
}

private struct PlayerPresentationProgressKey: EnvironmentKey { static let defaultValue: Double = 0 }

public extension EnvironmentValues {
    /// How far the big player is open (0...1); the content containers recede by it.
    var swiftlyPlayerPresentationProgress: Double {
        get { self[PlayerPresentationProgressKey.self] }
        set { self[PlayerPresentationProgressKey.self] = newValue }
    }
}

public extension View {
    /// At the app root, once: hands `SwiftlyPlayerPresentation.shared.progress` down to the content containers.
    func swiftlyPlayerPresentationRoot() -> some View { modifier(PlayerPresentationRoot()) }

    /// On a page's content container only (its scroll view), never on the header, the glow or the bar: the content steps
    /// back while the big player is open.
    func swiftlyRecedesForPlayer() -> some View { modifier(RecedesForPlayer()) }
}

private struct PlayerPresentationRoot: ViewModifier {
    func body(content: Content) -> some View {
        content.environment(\.swiftlyPlayerPresentationProgress, SwiftlyPlayerPresentation.shared.progress)
    }
}

private struct RecedesForPlayer: ViewModifier {
    @Environment(\.swiftlyPlayerPresentationProgress) private var progress
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    /// The part of the container a scroll view shows right now; kept beside the view, so scrolling redraws nothing.
    @State private var port = RecedePort()

    func body(content: Content) -> some View {
        content
            // A geometry effect, not `scaleEffect`: the animated progress reaches it every frame without a new layout,
            // and the debug probe can read the scale actually drawn.
            .modifier(RecedeScale(progress: progress, reduceMotion: reduceMotion, port: port))
            .opacity(SwiftlyPlayerRecede.opacity(progress: progress))
            // **The spring is set here as well.** A page in a hosting controller of its own (a title page) gets the new
            // progress without the root's animation: its content jumped to 0.94 in one frame (measured on the iPad's
            // series page, 12.12.). On a root page this names the same spring a second time.
            .animation(SwiftlyPlayerRecede.animation(reduceMotion: reduceMotion), value: progress)
            // Content inside a scroll view steps back about the middle of what is on screen, not about the middle of the
            // whole list (a long page slid down instead of stepping back).
            .onGeometryChange(for: CGRect?.self) { $0.bounds(of: .scrollView) } action: { port.set($0) }
    }
}

/// The visible rectangle of the scroll view around a receding container, in the container's own coordinates.
private final class RecedePort: Sendable {
    private let visible = OSAllocatedUnfairLock<CGRect?>(initialState: nil)
    func set(_ rect: CGRect?) { visible.withLock { $0 = rect } }
    /// The point that stays where it is: the middle of the visible part, else the container's own middle.
    func middle(of size: CGSize) -> CGPoint {
        visible.withLock { $0 }.map { CGPoint(x: $0.midX, y: $0.midY) } ?? CGPoint(x: size.width / 2, y: size.height / 2)
    }
}

/// Scales about the middle of what is visible by the progress; draws only (transform), lays out nothing.
private struct RecedeScale: GeometryEffect {
    var progress: Double
    let reduceMotion: Bool
    let port: RecedePort

    var animatableData: Double {
        get { progress }
        set { progress = newValue }
    }

    func effectValue(size: CGSize) -> ProjectionTransform {
        let s = SwiftlyPlayerRecede.scale(progress: progress, reduceMotion: reduceMotion)
        SwiftlyRecedeLog.content(scale: s)
        guard s != 1 else { return ProjectionTransform() }
        let middle = port.middle(of: size)
        let t = CGAffineTransform(translationX: middle.x, y: middle.y)
            .scaledBy(x: s, y: s)
            .translatedBy(x: -middle.x, y: -middle.y)
        return ProjectionTransform(t)
    }
}

/// Test log (only with SWIFTLY_PLAYER_RECEDE_LOG=<file>): every drawn content scale and the presenter's probe lines, on one
/// clock (`CACurrentMediaTime`). The UI test reads it to prove "content below 1, root stays identity".
public enum SwiftlyRecedeLog {
    // Read once: `ProcessInfo.environment` copies the whole dictionary on every call.
    nonisolated public static let path = ProcessInfo.processInfo.environment["SWIFTLY_PLAYER_RECEDE_LOG"]

    nonisolated static func content(scale: CGFloat) {
        guard path != nil, scale < 1 else { return }
        write(String(format: "content scale %.4f", Double(scale)))
    }

    nonisolated public static func write(_ text: String) {
        guard let path else { return }
        let data = Data("\(CACurrentMediaTime()) \(text)\n".utf8)
        if let h = FileHandle(forWritingAtPath: path) { h.seekToEndOfFile(); h.write(data); try? h.close() }
        else { try? data.write(to: URL(fileURLWithPath: path)) }
    }
}
