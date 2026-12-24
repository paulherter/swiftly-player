import Foundation
#if canImport(UIKit)
import UIKit
#endif

/// **Keeps the machine awake while a picture plays.** iPhone, iPad and Apple TV have `UIApplication.isIdleTimerDisabled`.
/// The Mac needs a system activity, or its display goes to sleep in the middle of a film (Discord, 17.12.). **The Mac app is
/// the iPad app (Mac Catalyst), so it has UIKit too**: asking for UIKit instead of for the Mac left the activity out of the
/// app people have. One activity is held while the clock runs (`hold(true)`) and ended on pause, stop and close
/// (`hold(false)`). Calling it twice with the same value changes nothing.
@MainActor
final class PlaybackWake {
    static let shared = PlaybackWake()

    /// The system side, replaceable in a test.
    struct Backend {
        var begin: (ProcessInfo.ActivityOptions, String) -> NSObjectProtocol
        var end: (NSObjectProtocol) -> Void
        nonisolated(unsafe) static let activity = Backend(
            begin: { ProcessInfo.processInfo.beginActivity(options: $0, reason: $1) },
            end: { ProcessInfo.processInfo.endActivity($0) })
        #if canImport(UIKit) && !targetEnvironment(macCatalyst)
        /// The device's own switch; the token only says that it is on.
        nonisolated(unsafe) static let system = Backend(
            begin: { _, _ in
                MainActor.assumeIsolated { UIApplication.shared.isIdleTimerDisabled = true }
                return NSObject()
            },
            end: { _ in MainActor.assumeIsolated { UIApplication.shared.isIdleTimerDisabled = false } })
        #else
        nonisolated(unsafe) static let system = activity
        #endif
    }

    static let options: ProcessInfo.ActivityOptions = [.idleDisplaySleepDisabled, .idleSystemSleepDisabled, .userInitiated]

    private let backend: Backend
    private var token: NSObjectProtocol?
    var isHolding: Bool { token != nil }

    init(backend: Backend = .system) { self.backend = backend }

    func hold(_ on: Bool) {
        if on {
            guard token == nil else { return }
            token = backend.begin(Self.options, "Swiftly is playing a video")
        } else if let t = token {
            token = nil
            backend.end(t)
        }
    }
}
