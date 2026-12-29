import SwiftUI

/// **The corners of iPhone, iPad and Mac: three steps.** 8 for a small picture, 16 for a picture, a card or a row, 24 for a surface
/// (menu, group, side column, floating bar). Inside a surface everything is 8 less, with 8 between. Always `.continuous`.
///
/// The Apple TV keeps the values it was drawn with, and so do the Rust surfaces and Android: they read `tokens-final.json`, which
/// this file leaves alone. Buttons (16), search fields (22), sheets (38) and pills stay tokens; nothing gets rounder there.
public enum SwiftlyCorner {
    /// A small picture, and what stands inside a corner of 16.
    public static let small = SwiftlyTokens.Radius.small
    public static let coverMini = on(8, tv: SwiftlyTokens.Radius.coverMini)
    /// A row or a control with a surface of its own.
    public static let control = on(16, tv: SwiftlyTokens.Radius.control)
    public static let tileSmall = on(16, tv: SwiftlyTokens.Radius.tileSmall)
    public static let tileWide = on(16, tv: SwiftlyTokens.Radius.tileWide)
    public static let menuRow = on(16, tv: SwiftlyTokens.Radius.menuRow)
    /// A row of the sidebar or of a library list.
    public static let sideRow = on(16, tv: SwiftlyTokens.Radius.small)
    public static let card = on(24, tv: SwiftlyTokens.Radius.card)
    public static let area = on(24, tv: SwiftlyTokens.Radius.area)
    public static let group = on(24, tv: SwiftlyTokens.Radius.group)
    public static let menu = on(24, tv: SwiftlyTokens.Radius.menu)

    private static func on(_ value: CGFloat, tv: CGFloat) -> CGFloat {
        #if os(tvOS)
        tv
        #else
        value
        #endif
    }
}
