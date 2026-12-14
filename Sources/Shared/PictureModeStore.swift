import Foundation
import SwiftlyCore

/// The remembered picture format of the player (`bildformat`: original, zoom, fill).
///
/// Before the third choice existed the screen kept a bool, `bildfuellend`. It is read once as "fill" when `bildformat`
/// is unset; `save` keeps writing it for the screens that still read it (Mac, Apple TV layers) until they take the mode.
enum PictureModeStore {
    static let key = "bildformat"
    static let legacyKey = "bildfuellend"

    static func load(_ defaults: UserDefaults = .standard) -> PlayerPictureMode {
        if let word = defaults.string(forKey: key) { return mode(word) }
        let migrated: PlayerPictureMode = defaults.bool(forKey: legacyKey) ? .fill : .original
        defaults.set(word(migrated), forKey: key)
        return migrated
    }

    static func save(_ mode: PlayerPictureMode, _ defaults: UserDefaults = .standard) {
        defaults.set(word(mode), forKey: key)
        defaults.set(mode == .fill, forKey: legacyKey)
    }

    static func word(_ mode: PlayerPictureMode) -> String {
        switch mode {
        case .original: "original"
        case .zoom: "zoom"
        case .fill: "fill"
        }
    }

    static func mode(_ word: String) -> PlayerPictureMode {
        switch word {
        case "zoom": .zoom
        case "fill": .fill
        default: .original
        }
    }
}
