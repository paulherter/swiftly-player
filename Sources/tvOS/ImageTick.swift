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
/// before the picture is free. One owner, one wait.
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
        guard let manager = window?.avDisplayManager else { return .unreachable }
        return manager.isDisplayCriteriaMatchingEnabled ? .ready : .disabled
    }

    /// **The viewer decides whether the output follows the film**, not us.
    ///
    /// Measured on a device: the same episode played smoothly in Swiftfin, which did not
    /// switch the frame rate, and stuttered here while every counter read zero. 24 Hz native
    /// is right on paper, every frame equally long, but on a TV whose motion processing
    /// smooths at 60 Hz it can still look worse. That depends on the device, not the file, so
    /// it is a setting and not a rule. Off hands the panel to the host side of the engine
    /// (`DisplayCriteriaOwner.host`) without criteria: the output stays in the mode chosen in
    /// tvOS Settings.
    ///
    /// On is the default: for most TVs it is right.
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
