#if os(iOS)
import Foundation

/// The redesign switches of the iPhone/iPad app. Each one is read once at launch from UserDefaults (also fed by the
/// launch argument `-redesign.<name> YES`) or from the environment (`SWIFTLY_REDESIGN_<NAME>=1`, used by the gates).
/// All are off by default; the default flips in its own commit after the gate and the review.
enum RedesignFlag {
    private static func on(_ key: String, env: String) -> Bool {
        ProcessInfo.processInfo.environment[env] == "1" || UserDefaults.standard.bool(forKey: key)
    }

    /// `redesign.tabbar`: the bottom tab bar's new look (glass strip, token label, glyph pop, press 0.88).
    #if SWIFTLY_MUSIC
    /// Swiftly Music: always on.
    static let tabbar = true
    #else
    static let tabbar = on("redesign.tabbar", env: "SWIFTLY_REDESIGN_TABBAR")
    #endif
}
#endif
