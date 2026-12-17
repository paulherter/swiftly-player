import Foundation

/// **Keeps the machine awake while a picture plays.** On iOS/iPadOS/tvOS `UIApplication.isIdleTimerDisabled` does that
/// (set in `AetherPlayerEngine`); the native Mac has no such switch: without an activity the Mac went to display/idle sleep
/// in the middle of a film (Discord, 17.12.). One activity is held while the clock runs (`hold(true)`) and ended on pause, stop and
/// close (`hold(false)`). Calling it twice with the same value changes nothing.
@MainActor
final class PlaybackWake {
    static let shared = PlaybackWake()

    /// The system side, replaceable in a test.
    struct Backend {
        var begin: (ProcessInfo.ActivityOptions, String) -> NSObjectProtocol
        var end: (NSObjectProtocol) -> Void
        nonisolated(unsafe) static let system = Backend(
            begin: { ProcessInfo.processInfo.beginActivity(options: $0, reason: $1) },
            end: { ProcessInfo.processInfo.endActivity($0) })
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
