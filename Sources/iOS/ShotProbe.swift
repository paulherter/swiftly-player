#if DEBUG && targetEnvironment(macCatalyst)
import UIKit

/// Proof hook for the Mac (Catalyst): the app draws its own window into a picture.
/// A script cannot take it: `screencapture` needs the Screen Recording right of the calling process and asks the person
/// at the Mac. (The window server's own picture of the window, asked for by the app, comes back without the app's
/// content on Catalyst; `drawHierarchy` shows the blurs as the screen does, compared with a real window picture of the
/// blur test app on 11.12.)
/// - Launch with env `SWIFTLY_SHOT_DIR=<folder>`.
/// - Write the picture's name into `<folder>/next`, then `notifyutil -p de.swiftly.debug.shot`.
/// - `<folder>/<name>.png` is the app's window at 2 pixels per point, whatever the screen.
enum ShotProbe {
    static func apply() {
        guard ProcessInfo.processInfo.environment["SWIFTLY_SHOT_DIR"] != nil else { return }
        CFNotificationCenterAddObserver(CFNotificationCenterGetDarwinNotifyCenter(), nil, { _, _, _, _, _ in
            Task { @MainActor in ShotProbe.shoot() }
        }, "de.swiftly.debug.shot" as CFString, nil, .deliverImmediately)
    }

    @MainActor private static func shoot() {
        guard let folder = ProcessInfo.processInfo.environment["SWIFTLY_SHOT_DIR"].map({ URL(fileURLWithPath: $0, isDirectory: true) }),
              let name = (try? String(contentsOf: folder.appendingPathComponent("next"), encoding: .utf8))?
                .trimmingCharacters(in: .whitespacesAndNewlines), !name.isEmpty else { NSLog("ShotProbe: no name"); return }
        let windows = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }.flatMap(\.windows)
        guard let window = windows.first(where: \.isKeyWindow) ?? windows.first else { NSLog("ShotProbe: no window for \(name)"); return }
        let format = UIGraphicsImageRendererFormat(); format.scale = 2; format.opaque = true
        let image = UIGraphicsImageRenderer(size: window.bounds.size, format: format).image { _ in
            window.drawHierarchy(in: window.bounds, afterScreenUpdates: true)
        }
        // Written beside its place first: the script waits for the finished file.
        let part = folder.appendingPathComponent("\(name).part"), file = folder.appendingPathComponent("\(name).png")
        try? image.pngData()?.write(to: part)
        try? FileManager.default.removeItem(at: file)
        try? FileManager.default.moveItem(at: part, to: file)
        NSLog("ShotProbe: \(name) \(Int(window.bounds.width))x\(Int(window.bounds.height))")
    }
}
#endif
