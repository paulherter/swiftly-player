import SwiftUI
#if canImport(UIKit) && !os(tvOS)
import UIKit
#endif

/// The one place the app's haptics come from: iPhone and iPad only. Apple TV has nothing that vibrates, and the Mac test
/// app (Catalyst, or the iPad app on a Mac) has only the trackpad, where a tap on every button irritates more than it helps.
///
/// Apple keeps haptics under "Reduce Motion": the setting removes movement, not touch feedback. So nothing here asks for it.
/// Few on purpose: a selection tick for pickers, toggles, menu rows and pull-to-refresh; a light or medium tap for a press
/// that does something; a success notice for a finished gift. Tab switches have none, as in Apple TV and Apple Music; the
/// system's context menu brings its own.
public enum SwiftlyHaptics {
    public enum Weight: Sendable { case light, medium }

    /// True on iPhone and iPad; false on Apple TV and on a Mac.
    public static let available: Bool = {
        #if canImport(UIKit) && !os(tvOS) && !targetEnvironment(macCatalyst)
        return !ProcessInfo.processInfo.isiOSAppOnMac
        #else
        return false
        #endif
    }()

    /// The tick of a changed selection (picker, segment, menu row, switch, refresh).
    @MainActor public static func select() {
        #if canImport(UIKit) && !os(tvOS) && !targetEnvironment(macCatalyst)
        guard available else { return }
        UISelectionFeedbackGenerator().selectionChanged()
        #endif
    }

    /// The tap of a press that does something.
    @MainActor public static func tap(_ weight: Weight) {
        #if canImport(UIKit) && !os(tvOS) && !targetEnvironment(macCatalyst)
        guard available else { return }
        UIImpactFeedbackGenerator(style: weight == .light ? .light : .medium).impactOccurred()
        #endif
    }

    /// Something finished well (a gift arrived, a hint was accepted).
    @MainActor public static func success() {
        #if canImport(UIKit) && !os(tvOS) && !targetEnvironment(macCatalyst)
        guard available else { return }
        UINotificationFeedbackGenerator().notificationOccurred(.success)
        #endif
    }

    /// Something the user asked for failed (a wrong password, a change the server refused). Rare: never for a page that did
    /// not load by itself.
    @MainActor public static func error() {
        #if canImport(UIKit) && !os(tvOS) && !targetEnvironment(macCatalyst)
        guard available else { return }
        UINotificationFeedbackGenerator().notificationOccurred(.error)
        #endif
    }
}

/// **Ticks under a moving finger** (a swipe passing its commit point, a slider reaching its end). A generator made at the
/// moment of the tick first has to wake the Taptic Engine, so the tick lands late behind the finger. This one is kept and
/// woken with `prepare()` when the drag begins. One for the whole app: only one finger drags at a time. Outside a drag use
/// `SwiftlyHaptics`.
@MainActor
public final class SwiftlyDragHaptics {
    public static let shared = SwiftlyDragHaptics()

    #if canImport(UIKit) && !os(tvOS) && !targetEnvironment(macCatalyst)
    private lazy var light = UIImpactFeedbackGenerator(style: .light)
    private lazy var medium = UIImpactFeedbackGenerator(style: .medium)
    private lazy var selection = UISelectionFeedbackGenerator()
    #endif

    private init() {}

    /// Call when the drag begins. The engine falls asleep again by itself after a moment, so every tick wakes it for the next.
    public func prepare(_ weight: SwiftlyHaptics.Weight = .light) {
        #if canImport(UIKit) && !os(tvOS) && !targetEnvironment(macCatalyst)
        guard SwiftlyHaptics.available else { return }
        (weight == .light ? light : medium).prepare()
        #endif
    }

    public func tap(_ weight: SwiftlyHaptics.Weight = .light) {
        #if canImport(UIKit) && !os(tvOS) && !targetEnvironment(macCatalyst)
        guard SwiftlyHaptics.available else { return }
        let generator = weight == .light ? light : medium
        generator.impactOccurred()
        generator.prepare()
        #endif
    }

    /// The same for the selection tick (a row passing the places of a list).
    public func prepareSelect() {
        #if canImport(UIKit) && !os(tvOS) && !targetEnvironment(macCatalyst)
        guard SwiftlyHaptics.available else { return }
        selection.prepare()
        #endif
    }

    public func select() {
        #if canImport(UIKit) && !os(tvOS) && !targetEnvironment(macCatalyst)
        guard SwiftlyHaptics.available else { return }
        selection.selectionChanged()
        selection.prepare()
        #endif
    }
}

private struct SwiftlyHapticOnChange<T: Equatable>: ViewModifier {
    let trigger: T
    let when: ((T, T) -> Bool)?
    let play: @MainActor () -> Void

    func body(content: Content) -> some View {
        content.onChange(of: trigger) { old, new in
            if when?(old, new) ?? true { play() }
        }
    }
}

extension View {
    /// Pull to refresh with Apple's tick at the moment the refresh starts.
    public func swiftlyRefreshable(_ action: @escaping @MainActor @Sendable () async -> Void) -> some View {
        refreshable {
            await MainActor.run { SwiftlyHaptics.select() }
            await action()
        }
    }

    /// The selection tick whenever `trigger` changes (iPhone and iPad only; `when` filters the changes that tick).
    /// Use this instead of `.sensoryFeedback(.selection, …)`, which also plays on a Mac trackpad.
    public func swiftlySelectionTick<T: Equatable>(_ trigger: T, when: ((T, T) -> Bool)? = nil) -> some View {
        modifier(SwiftlyHapticOnChange(trigger: trigger, when: when, play: { SwiftlyHaptics.select() }))
    }

    /// The success notice when `trigger` changes and `when` agrees (iPhone and iPad only).
    public func swiftlySuccessTick<T: Equatable>(_ trigger: T, when: ((T, T) -> Bool)? = nil) -> some View {
        modifier(SwiftlyHapticOnChange(trigger: trigger, when: when, play: { SwiftlyHaptics.success() }))
    }
}
