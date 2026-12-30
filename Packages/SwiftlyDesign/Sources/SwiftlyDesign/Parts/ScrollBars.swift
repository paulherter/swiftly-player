import SwiftUI

extension ScrollIndicatorVisibility {
    /// **No scroll bar, on the Mac too.** `.hidden` is only a wish there: with a mouse connected, or "Show scroll bars:
    /// Always", macOS draws its grey bars all the same, across the titles of a row. `.never` keeps them away. The rows have
    /// their own ways to move without a trackpad: the arrows at the row, and Shift with the mouse wheel.
    public static var swiftlyNone: ScrollIndicatorVisibility {
        #if os(macOS) || targetEnvironment(macCatalyst)
        .never
        #else
        .hidden
        #endif
    }
}

extension View {
    /// The scroll views inside show no bar, on any device (`ScrollIndicatorVisibility.swiftlyNone`).
    public func swiftlyNoScrollBars() -> some View { scrollIndicators(.swiftlyNone) }
}
