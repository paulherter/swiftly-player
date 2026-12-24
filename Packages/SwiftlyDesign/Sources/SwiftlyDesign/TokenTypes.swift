import CoreGraphics
import SwiftUI

/// Colour with a light and a dark value (hex RGB) and an alpha. The design is dark-only today,
/// so light equals dark; the pair stays so a light look needs no API change.
public struct ColorToken: Sendable, Equatable {
    public let light: UInt32
    public let dark: UInt32
    public let alpha: Double

    public init(light: UInt32, dark: UInt32, alpha: Double) {
        self.light = light
        self.dark = dark
        self.alpha = alpha
    }

    public var color: Color {
        if light == dark { return Self.make(dark, alpha) }
        #if canImport(UIKit)
        return Color(UIColor { $0.userInterfaceStyle == .dark ? Self.ui(dark, alpha) : Self.ui(light, alpha) })
        #else
        return Color(NSColor(name: nil) { $0.bestMatch(from: [.darkAqua, .aqua]) == .darkAqua ? Self.ns(dark, alpha) : Self.ns(light, alpha) })
        #endif
    }

    private static func make(_ hex: UInt32, _ a: Double) -> Color {
        Color(.sRGB,
              red: Double((hex >> 16) & 0xFF) / 255,
              green: Double((hex >> 8) & 0xFF) / 255,
              blue: Double(hex & 0xFF) / 255,
              opacity: a)
    }

    #if canImport(UIKit)
    /// The dark value as a UIColor, for UIKit code that cannot take a SwiftUI Color.
    public var uiColor: UIColor { Self.ui(dark, alpha) }

    private static func ui(_ hex: UInt32, _ a: Double) -> UIColor {
        UIColor(red: CGFloat((hex >> 16) & 0xFF) / 255, green: CGFloat((hex >> 8) & 0xFF) / 255,
                blue: CGFloat(hex & 0xFF) / 255, alpha: a)
    }
    #else
    private static func ns(_ hex: UInt32, _ a: Double) -> NSColor {
        NSColor(srgbRed: CGFloat((hex >> 16) & 0xFF) / 255, green: CGFloat((hex >> 8) & 0xFF) / 255,
                blue: CGFloat(hex & 0xFF) / 255, alpha: a)
    }
    #endif
}

public enum TypeWeight: Sendable {
    case regular, medium, semibold, bold, extrabold

    public var fontWeight: Font.Weight {
        switch self {
        case .regular: .regular
        case .medium: .medium
        case .semibold: .semibold
        case .bold: .bold
        case .extrabold: .heavy
        }
    }
}

public struct TypeToken: Sendable, Equatable {
    public let size: CGFloat
    public let weight: TypeWeight
    /// Points, as in the design file.
    public let tracking: CGFloat
    public let lineHeight: CGFloat

    public init(size: Double, weight: TypeWeight, tracking: Double, lineHeight: Double) {
        self.size = CGFloat(size)
        self.weight = weight
        self.tracking = CGFloat(tracking)
        self.lineHeight = CGFloat(lineHeight)
    }
}

/// One motion token. Everything is an interruptible spring: `response` is the duration of the
/// old ease curve, `damping` 1 means no overshoot.
public struct MotionToken: Sendable, Equatable {
    public let response: Double
    public let damping: Double
    public let exitResponse: Double?
    public let scale: CGFloat?

    public init(response: Double, damping: Double, exitResponse: Double? = nil, scale: Double? = nil) {
        self.response = response
        self.damping = damping
        self.exitResponse = exitResponse
        self.scale = scale.map { CGFloat($0) }
    }
}

public struct ShadowToken: Sendable, Equatable {
    public let color: ColorToken
    public let blur: CGFloat
    public let y: CGFloat

    public init(color: UInt32, alpha: Double, blur: Double, y: Double) {
        self.color = ColorToken(light: color, dark: color, alpha: alpha)
        self.blur = CGFloat(blur)
        self.y = CGFloat(y)
    }
}

public struct BlurToken: Sendable, Equatable {
    public let radius: CGFloat
    public let saturate: CGFloat
    public let height: CGFloat
    public let layers: Int
    /// Progressive blur: how many layer steps the mask of one layer takes to run from opaque to clear (design: 1.4).
    public let maskRamp: CGFloat
    /// The dark tone over the blur: alpha by share of the height from the edge (0) to clear (1).
    public let tone: [ToneStop]

    public struct ToneStop: Sendable, Equatable {
        public let at: Double
        public let alpha: Double
    }

    public init(radius: Double, saturate: Double, height: Double, layers: Int, maskRamp: Double = 0,
                tone: [(Double, Double)] = []) {
        self.radius = CGFloat(radius)
        self.saturate = CGFloat(saturate)
        self.height = CGFloat(height)
        self.layers = layers
        self.maskRamp = CGFloat(maskRamp)
        self.tone = tone.map { ToneStop(at: $0.0, alpha: $0.1) }
    }
}

/// One stop of a fade curve: opacity `alpha` at `at` (0 to 1 along the fade).
public struct BackdropStop: Sendable, Equatable {
    public let at: Double
    public let alpha: Double

    public init(at: Double, alpha: Double) {
        self.at = at
        self.alpha = alpha
    }
}

public extension Color {
    /// A grey from a token value (`Color(white:)`), so a part never types the grey.
    static func swiftlyGrey(_ white: CGFloat) -> Color { Color(white: Double(white)) }
    /// The same grey in the explicit sRGB space, with an opacity.
    static func swiftlySRGBGrey(_ white: CGFloat, opacity: CGFloat) -> Color { Color(.sRGB, white: Double(white), opacity: Double(opacity)) }
}
