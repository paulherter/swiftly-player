import SwiftUI

extension Font {
    /// Onest at the size and weight of a type-scale token. Scales with Dynamic Type; `swiftlyFixed(_:)` does not.
    public static func swiftly(_ token: TypeToken) -> Font {
        .custom(SwiftlyTokens.fontFamily, size: token.size, relativeTo: token.relativeStyle).weight(token.weight.fontWeight)
    }
}

extension TypeToken {
    fileprivate var relativeStyle: Font.TextStyle {
        switch size {
        case 28...: .title
        case 20...: .title3
        case 15...: .body
        case 12...: .footnote
        default: .caption2
        }
    }
}

private struct SwiftlyTextModifier: ViewModifier {
    let token: TypeToken
    func body(content: Content) -> some View {
        content.font(.swiftly(token)).tracking(token.tracking)
    }
}

extension View {
    /// Font + tracking of a type-scale token. Use `.monospacedDigit()` on top for changing numbers.
    public func swiftlyText(_ token: TypeToken) -> some View {
        modifier(SwiftlyTextModifier(token: token))
    }
}

extension Font {
    /// Onest at the exact size of a type-scale token, **not** scaled by Dynamic Type. The app's own screens are laid out
    /// with fixed sizes; this variant keeps their widths while `swiftly(_:)` serves the scaling parts.
    public static func swiftlyFixed(_ token: TypeToken) -> Font {
        .custom(SwiftlyTokens.fontFamily, fixedSize: token.size).weight(token.weight.fontWeight)
    }
}

private struct SwiftlyFixedTextModifier: ViewModifier {
    let token: TypeToken
    func body(content: Content) -> some View {
        content.font(.swiftlyFixed(token)).tracking(token.tracking)
    }
}

extension View {
    /// Font + tracking of a type-scale token at its exact size (no Dynamic Type), see ``Font/swiftlyFixed(_:)``.
    public func swiftlyTextFixed(_ token: TypeToken) -> some View {
        modifier(SwiftlyFixedTextModifier(token: token))
    }
}
