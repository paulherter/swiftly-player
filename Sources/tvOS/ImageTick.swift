import AVKit
import UIKit

/// Whether the TV may follow the film's frame rate, and what it runs at now.
///
/// Why it matters: a film is 23.976 or 24 fps, but the Apple TV outputs 60 Hz. 24 does not
/// divide into 60, so every other frame is shown three times and the rest twice (3:2
/// pulldown). Motion alternates between too fast and too slow, pans show it at once, and no
/// counter reports anything because no frame is lost.
///
/// **The engine switches the output, not the app.** AetherEngine writes
/// `AVDisplayManager.preferredDisplayCriteria` before the item loads and holds `play()` until
/// tvOS reports the switch done (`DisplayCriteriaOwner.engine`). The app writes no criteria of
/// its own: with a second writer the engine finds the panel already at the requested rate, takes
/// the switch for done and starts playing while tvOS still reports it running, so the sound runs
/// before the picture is free (GitHub #84). One owner, one wait. Swiftly's own switch off hands
/// the load to `.host`: the engine writes nothing and the output stays as tvOS Settings has it.
///
/// It depends on a device setting: without Settings > Video and Audio > Match Content >
/// Match Frame Rate tvOS ignores the request; `state` says why nothing switches.
@MainActor
enum FrameTick {
    /// The key window, not just any.
    ///
    /// `windows.first` is creation order, not on-screen order. If it hits a window not tied to
    /// a screen, no display manager comes out, which looks exactly like the user having turned
    /// matching off. Two very different causes with the same symptom.
    private static var window: UIWindow? {
        let all = UIApplication.shared.connectedScenes
            .compactMap { $0 as? UIWindowScene }
            .flatMap(\.windows)
        return all.first(where: \.isKeyWindow) ?? all.first
    }

    private static var handler: AVDisplayManager? { window?.avDisplayManager }

    /// Why the output follows the film or not.
    enum Snapshot {
        /// The TV switches along.
        case ready
        /// "Match Frame Rate" is off in the device settings.
        case disabled
        /// No display manager reachable, so the cause is on our side, not the device.
        case unreachable
        /// Turned off in Swiftly: Settings > Playback.
        case inSwiftlyOut
    }

    static var state: Snapshot {
        // The app's own switch first: it is the one the viewer just flipped, so its answer should show first.
        guard allowedInSwiftly else { return .inSwiftlyOut }
        guard let handler else { return .unreachable }
        return handler.isDisplayCriteriaMatchingEnabled ? .ready : .disabled
    }

    /// Whether we may switch at all: the frame-rate match setting, on by default.
    ///
    /// Measured on a device: the same episode plays smoothly in Swiftfin, which does not
    /// switch the frame rate, while ours stuttered on a TV whose motion processing smooths at 60 Hz.
    /// That depends on the device, not the file, so the viewer decides.
    static var allowedInSwiftly: Bool {
        UserDefaults.standard.object(forKey: "bildrateAnpassen") as? Bool ?? true
    }

    /// What the output is running at now.
    ///
    /// The only number that really says whether the TV switched. Everything else is intent.
    /// Taken from the same window as the manager, not `UIScreen.main`: two answers about the same display should share a source.
    static var screenTick: Int {
        window?.screen.maximumFramesPerSecond ?? UIScreen.main.maximumFramesPerSecond
    }
}
