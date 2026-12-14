import SwiftUI
import SwiftlyDesign

// The app's side of the menu and sheet families of the design package (`Parts/Menu.swift`, `Parts/Sheet.swift`): the
// typeface and icons, the accent that follows the chosen look, the warning colour and the words of the few fixed labels.
// Drawing, sizes, modes and physics live in the package; this file only says what is Music's.

extension SwiftlyTypeface {
    /// The parts draw in the app's current typeface (`Font.app`: Onest with `redesign.font`, else Inter).
    static let musicParts = SwiftlyTypeface(font: { Font.app(size: $0.size, weight: $0.weight.fontWeight) },
                                            tracking: { AppFont.onest ? $0.tracking : 0 })
}

extension SwiftlyMenuLook {
    @MainActor
    static var music: SwiftlyMenuLook {
        SwiftlyMenuLook(
            accent: Theme.accent, typeface: .musicParts,
            icon: { name, size in Image(icon: name, size: size) },
            sleepRemaining: { _ in AnyView(EmptyView()) },
            putFocus: { $0() },
            on: String(localized: "An"), off: String(localized: "Aus"), connecting: String(localized: "Verbinde …"),
            backLabel: String(localized: "Zurück"), searchLabel: String(localized: "Suchen …"))
    }
}

extension SwiftlySheetLook {
    @MainActor
    static var music: SwiftlySheetLook {
        SwiftlySheetLook(typeface: .musicParts, accent: Theme.accent, warning: { Theme.warning },
                         icon: { name, size in Image(icon: name, size: size) },
                         cancel: String(localized: "Abbrechen"))
    }
}

extension View {
    /// Everything below draws its menus (box, rows) and sheets in Music's look. Set once at the root.
    @MainActor
    func musicMenuSheetLook() -> some View {
        environment(\.swiftlyTypeface, .musicParts).environment(\.swiftlyMenuLook, .music).environment(\.swiftlySheetLook, .music)
    }
}
