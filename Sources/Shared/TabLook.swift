import SwiftUI
import SwiftlyDesign

/// The app's side of the one tab bar family (`SwiftlyTabBar` in the design package): the colours that follow the chosen
/// look, passed in once here. Shape, sizes, press, pop, ground and the edge veil all live in the package.
extension SwiftlyTabLook {
    static var app: SwiftlyTabLook {
        #if os(macOS)
        SwiftlyTabLook(accent: Theme.accent, idle: Theme.fontVeryQuiet, ground: Theme.reason, line: Theme.line,
                       listIdle: Theme.fontQuiet, listHover: Theme.font, hoverFill: Theme.hoverArea,
                       listGround: Theme.groupsArea, quiet: Theme.fontVeryQuiet)
        #else
        SwiftlyTabLook(accent: Theme.accent, idle: Theme.fontVeryQuiet, ground: Theme.reason, line: Theme.line)
        #endif
    }
}
