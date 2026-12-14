import Foundation

/// **"Cover im Player"**: the cover of the Wiedergabe sheet with a frame (corner and shadow) or borderless (edge to
/// edge, melting into the ground). Stored on this device only.
enum PlayerCover {
    static let key = "appearance.player_cover"
    static let framedValue = "frame"
    static let borderlessValue = "borderless"

    static var borderless: Bool {
        UserDefaults.standard.string(forKey: key) == borderlessValue
    }

    static func name(_ value: String) -> String {
        value == borderlessValue ? String(localized: "Randlos") : String(localized: "Rahmen")
    }
}
