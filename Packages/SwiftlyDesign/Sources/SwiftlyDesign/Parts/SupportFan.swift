import SwiftUI

// The fan of look icons that stands for "Support Swiftly" everywhere: five real icons, the app's own in the middle.
// One part, two places it can lie. Model-free: pictures go in, back to front order and angles are the part's.

/// **An app icon drawn as an icon**: its corner, its hairline and its shadow, all in the ratio of its size.
public struct SwiftlyIconTile: View {
    private let picture: Image
    private let size: CGFloat

    public init(_ picture: Image, size: CGFloat) { self.picture = picture; self.size = size }

    public var body: some View {
        let shape = RoundedRectangle(cornerRadius: size * Self.corner, style: .continuous)
        picture
            .resizable()
            .interpolation(.high)
            .frame(width: size, height: size)
            .clipShape(shape)
            .overlay { shape.strokeBorder(.white.opacity(Self.hairline), lineWidth: 0.5) }
            .background { shape.fill(.black).shadow(color: .black.opacity(Self.shade), radius: size * 0.1, y: size * 0.06) }
    }

    /// Corner to side, as on the home screen.
    public static let corner: CGFloat = 0.235
    private static let hairline = 0.17
    private static let shade = 0.6
}

/// Where the fan lies.
public enum SwiftlyIconFanPlace: Sendable, Equatable {
    /// It rises out of the lower edge of the card that clips it. Only in the hint on the home page.
    case edge
    /// Every icon whole, the middle of the fan on the middle of the row. Every row "Support Swiftly".
    case centred
}

/// How one icon of the fan stands.
struct SwiftlyFanPose: Equatable {
    /// Shares of the icon's size.
    var x: CGFloat = 0
    var y: CGFloat = 0
    var turn: Double = 0
    var scale: CGFloat = 1
}

public enum SwiftlyIconFanMetric {
    /// The icon's side.
    public static func icon(_ place: SwiftlyIconFanPlace, wide: Bool) -> CGFloat {
        switch place {
        case .edge: wide ? 76 : 64
        case .centred: 42
        }
    }
    /// The room the fan takes in its card or row.
    public static func room(_ place: SwiftlyIconFanPlace, wide: Bool) -> CGSize {
        switch place {
        case .edge: wide ? CGSize(width: 220, height: 96) : CGSize(width: 190, height: 78)
        case .centred: CGSize(width: 122, height: 52)
        }
    }

    /// The poses from left to right; the middle one is the last to be drawn.
    static func poses(_ place: SwiftlyIconFanPlace, dealt: Bool, open: Bool) -> [SwiftlyFanPose] {
        switch place {
        case .centred:
            return mirrored(outer: .init(x: 0.78, y: 0.07, turn: 14, scale: 0.74),
                            inner: .init(x: 0.44, y: 0.02, turn: 7, scale: 0.87), middle: .init())
        case .edge where !dealt:
            return mirrored(outer: .init(y: 0.2, scale: 0.8), inner: .init(y: 0.2, scale: 0.8), middle: .init(y: 0.24))
        case .edge where open:
            return mirrored(outer: .init(x: 0.76, y: 0.04, turn: 24, scale: 0.8),
                            inner: .init(x: 0.42, y: -0.01, turn: 12, scale: 0.91), middle: .init(y: -0.04))
        case .edge:
            return mirrored(outer: .init(x: 0.68, y: 0.06, turn: 20, scale: 0.78),
                            inner: .init(x: 0.38, y: 0.01, turn: 10, scale: 0.89), middle: .init())
        }
    }

    private static func mirrored(outer: SwiftlyFanPose, inner: SwiftlyFanPose, middle: SwiftlyFanPose) -> [SwiftlyFanPose] {
        func left(_ p: SwiftlyFanPose) -> SwiftlyFanPose { .init(x: -p.x, y: p.y, turn: -p.turn, scale: p.scale) }
        return [left(outer), left(inner), middle, inner, outer]
    }
}

/// **Five look icons in a fan.** `edge` opens once when it comes on screen and a little further under the pointer (`open`);
/// `centred` stands still.
public struct SwiftlyIconFan: View {
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    private let icons: [Image]
    private let place: SwiftlyIconFanPlace
    private let wide: Bool
    private let open: Bool
    @State private var dealt = false

    /// - Parameter icons: five pictures from left to right; the third is the app's own icon.
    public init(icons: [Image], place: SwiftlyIconFanPlace, wide: Bool = false, open: Bool = false) {
        self.icons = Array(icons.prefix(5)); self.place = place; self.wide = wide; self.open = open
    }

    public var body: some View {
        let size = SwiftlyIconFanMetric.icon(place, wide: wide), room = SwiftlyIconFanMetric.room(place, wide: wide)
        let poses = SwiftlyIconFanMetric.poses(place, dealt: dealt || reduceMotion, open: open && !reduceMotion)
        // From the edge the icons turn around a point under the card, in a row around their own middle.
        let pivot = place == .edge ? UnitPoint(x: 0.5, y: 1.3) : .center
        ZStack {
            ForEach(icons.indices, id: \.self) { i in
                let pose = poses[i]
                SwiftlyIconTile(icons[i], size: size)
                    .scaleEffect(pose.scale, anchor: pivot)
                    .rotationEffect(.degrees(pose.turn), anchor: pivot)
                    .offset(x: pose.x * size, y: pose.y * size)
                    .zIndex(Double(2 - abs(i - 2)))
            }
        }
        .offset(y: place == .edge ? room.height * 0.12 : 0)
        .frame(width: room.width, height: room.height)
        .animation(reduceMotion ? nil : SwiftlyMotion.Support.deal, value: dealt)
        .animation(reduceMotion ? nil : SwiftlyMotion.Support.deal, value: open)
        .accessibilityHidden(true)
        .task {
            guard place == .edge, !dealt else { return }
            try? await Task.sleep(for: SwiftlyMotion.Support.dealWait)
            dealt = true
        }
    }
}
