import SwiftUI
#if canImport(SwiftlyDesign)
import SwiftlyDesign
#endif
#if canImport(UIKit)
import UIKit
#elseif canImport(AppKit)
import AppKit
#endif

/// The app's typeface. Inter on iPhone, iPad and Mac, where it is bundled; the system
/// font on TV until it gets the same design. On iPhone, `Font.app`
/// is Onest at the same fixed size.
enum AppFont {
    static let family = "Inter Variable"

    /// Onest on iPhone, iPad and TV, when the family is registered (`SwiftlyDesign.registerFonts()` at app start).
    static let onest: Bool = {
        #if (os(iOS) || os(tvOS)) && canImport(SwiftlyDesign)
        return UIFont.familyNames.contains(SwiftlyTokens.fontFamily)
        #else
        false
        #endif
    }()

    /// A `Font` cannot carry tracking (a tracking attribute on the font descriptor leaves SwiftUI's layout width unchanged,
    /// measured in `FontWidthTests`), so the parts that set text through `swiftlyText` look it up here: the Onest tracking
    /// of the type token with this size and weight, 0 when none matches. No line height lives here: a `Font` cannot carry
    /// one either, and `swiftlyText` does not apply the token's `lineHeight`; a part takes it from its token when it moves.
    /// `overlineBadge` (tracking 1.0, capitals) is left out on purpose: it is the badge's own style, not a size match.
    static func onestTracking(size: CGFloat, weight: Font.Weight) -> CGFloat {
        #if canImport(SwiftlyDesign)
        typealias T = SwiftlyTokens.TypeScale
        let all: [TypeToken] = [T.titlePerson, T.titleLarge, T.headingSection, T.headingRail, T.headingState, T.headingCategory, T.headingStateInline,
                                T.labelField, T.labelAccount, T.labelRow, T.labelPrimary, T.bodyDefault, T.labelLink, T.labelButton,
                                T.labelNotice, T.labelChip, T.labelActionSmall, T.labelMiniTitle, T.labelTile, T.labelGroup,
                                T.captionDefault, T.captionSmall, T.labelIndex, T.labelTab,
                                T.labelMicroTitle, T.labelMeta, T.labelMetaStrong, T.captionMedium, T.captionStrong, T.bodySmall,
                                T.labelRowMedium, T.labelFieldMedium, T.headingSectionSmall]
        return all.first { $0.size == size && $0.weight.fontWeight == weight }?.tracking ?? 0
        #else
        0
        #endif
    }

    static let bundled: Bool = {
        #if os(iOS)
        UIFont.familyNames.contains(family)
        #elseif os(tvOS)
        UIFont.familyNames.contains(family)
        #elseif os(macOS)
        NSFontManager.shared.availableFontFamilies.contains(family)
        #else
        false
        #endif
    }()
}

extension Font {
    /// Use instead of `.system(size:weight:)`: same size and weight, our typeface.
    static func app(size: CGFloat, weight: Font.Weight = .regular) -> Font {
        #if (os(iOS) || os(tvOS)) && canImport(SwiftlyDesign)
        if AppFont.onest { return .custom(SwiftlyTokens.fontFamily, fixedSize: size).weight(weight) }
        #endif
        return AppFont.bundled
            ? .custom(AppFont.family, fixedSize: size).weight(weight)
            : .system(size: size, weight: weight)
    }

    /// Like `app(size:weight:)`, but it follows Dynamic Type: `size` is the point size at the default content size and
    /// grows with the user's text size, in the steps of `style`. Parts with a fixed-height row cap the growth with
    /// `.dynamicTypeSize(...)` on the row, so the layout never breaks.
    static func appScaled(size: CGFloat, weight: Font.Weight = .regular, relativeTo style: Font.TextStyle = .body) -> Font {
        #if (os(iOS) || os(tvOS)) && canImport(SwiftlyDesign)
        if AppFont.onest { return .custom(SwiftlyTokens.fontFamily, size: size, relativeTo: style).weight(weight) }
        #endif
        return AppFont.bundled
            ? .custom(AppFont.family, size: size, relativeTo: style).weight(weight)
            : .system(size: size, weight: weight)
    }
}
