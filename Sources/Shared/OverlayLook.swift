import SwiftUI
import SwiftlyDesign

// The app's side of the sheet and toast families (`Parts/Sheet.swift`, `Parts/Toast.swift` in the design package): the
// typeface and icons, the warning colour that follows the chosen look, and the words of the fixed labels. Drawing, modes,
// sizes and physics live in the package; this file only says what is the app's.

extension SwiftlySheetLook {
    @MainActor
    static var app: SwiftlySheetLook {
        SwiftlySheetLook(typeface: .app, accent: Theme.accent, warning: { Theme.warning },
                         icon: { name, size in Image(icon: name, size: size) },
                         cancel: String(localized: "Abbrechen"))
    }
}

extension SwiftlyToastLook {
    @MainActor
    static var app: SwiftlyToastLook {
        SwiftlyToastLook(typeface: .app, warning: { Theme.warning }, icon: { name, size in Image(icon: name, size: size) })
    }
}

extension View {
    /// Everything below draws its sheets, toasts and menus in the app's look (words, typeface, icons). Set once at the root
    /// of each platform and again at the root of every separate UIKit hierarchy (`PlayerFrame`): an environment never
    /// crosses one, and the package defaults are not the app's words.
    @MainActor
    func appOverlayLook() -> some View {
        environment(\.swiftlySheetLook, .app).environment(\.swiftlyToastLook, .app).appMenuLook()
    }

    /// The app's bottom sheet around free content (`detail`): the card, its physics and the scrim. `light` is the glow the
    /// look puts at the top of the card (iPhone only).
    func sheet<ContentBody: View>(opened: Binding<Bool>, dimmed: Bool = true, light: Color? = nil, lightTint: Color? = nil,
                                  centeredOnMac: Bool = false,
                                  @ViewBuilder content: @escaping () -> ContentBody) -> some View {
        #if os(iOS)
        swiftlySheet(opened: opened, dimmed: dimmed, light: light.map { AnyView(CardLight(tone: $0, tint: lightTint)) }, centeredOnMac: centeredOnMac, content: content)
        #else
        swiftlySheet(opened: opened, dimmed: dimmed, centeredOnMac: centeredOnMac, content: content)
        #endif
    }
}

extension SwiftlySheet where Content == SwiftlyActionList {
    /// `action` sheet from the app's actions (`TitleAction`): server names stay verbatim, fixed words are looked up.
    init(opened: Binding<Bool>, title: String, actions: [TitleAction], note: LocalizedStringKey? = nil) {
        self.init(opened: opened, title: title,
                  actions: actions.map { SwiftlySheetAction(symbol: $0.symbol, title: $0.label, cautionary: $0.cautionary, perform: $0.perform) },
                  note: note)
    }
}
