import SwiftUI
import SwiftlyDesign

// The app's side of the one menu family (`Parts/Menu.swift` in the design package): the accent that follows the chosen look,
// the app's typeface and icons, the words of the few fixed labels, and the two views only the app can draw. The data of a
// level stays here as the core's plain data (the package owns the types, the names below keep call sites short); drawing,
// sizes (phone, pad, Mac, TV), modes and states live in the package.

typealias MenuCapsule = SwiftlyMenuCapsule
typealias MenuRowSpec = SwiftlyMenuRowSpec
typealias MenuSegmentsSpec = SwiftlyMenuSegmentsSpec
typealias MenuStepSpec = SwiftlyMenuStepSpec
typealias MenuFooterButton = SwiftlyMenuFooterButton
typealias MenuLevelSpec = SwiftlyMenuLevelSpec
typealias MenuColumn = SwiftlySheetColumn
typealias MenuGroup = SwiftlySheetGroup
typealias MenuAction = SwiftlyMenuAction
typealias MenuNavigator = SwiftlyMenuNavigator

extension SwiftlyMenuLook {
    @MainActor
    static var app: SwiftlyMenuLook {
        #if os(tvOS)
        let focus: @MainActor @Sendable (@MainActor @escaping () -> Void) async -> Void = { await LayersFocus.put($0) }
        #else
        let focus: @MainActor @Sendable (@MainActor @escaping () -> Void) async -> Void = { $0() }
        #endif
        // Apple TV never showed a remaining time.
        #if os(tvOS)
        let sleep: @MainActor @Sendable (Int64) -> AnyView = { _ in AnyView(EmptyView()) }
        #else
        let sleep: @MainActor @Sendable (Int64) -> AnyView = { AnyView(SleepRemainingLabel(deadlineMs: $0)) }
        #endif
        return SwiftlyMenuLook(
            accent: Theme.accent, typeface: .app,
            icon: { name, size in Image(icon: name, size: size) },
            sleepRemaining: sleep,
            putFocus: focus,
            on: String(localized: "An"), off: String(localized: "Aus"), connecting: String(localized: "Verbinde …"),
            backLabel: String(localized: "Zurück"), searchLabel: String(localized: "Untertitel suchen …"))
    }
}

extension View {
    /// Everything below draws its menus (box, rows, panel, native entries) in the app's look.
    @MainActor
    func appMenuLook() -> some View { environment(\.swiftlyMenuLook, .app) }
}
