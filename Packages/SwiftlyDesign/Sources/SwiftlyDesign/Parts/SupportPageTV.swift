#if os(tvOS)
import SwiftUI

/// Sizes of the support page on a television, in points of 1920 x 1080 (approved drawing `apple-tv-2/7-unterstuetzen`).
public enum SwiftlySupportTVMetric {
    static let iconsMiddle = CGPoint(x: 400, y: 476)
    static let left: CGFloat = 840
    static let width: CGFloat = 1000
    static let card = CGSize(width: 312, height: 240)
    static let gap: CGFloat = 32
    static let pill: CGFloat = 72
    /// The thank-you's two buttons: "Abspielen" of the Player, its height and corner.
    static let play: CGFloat = 80
    static let title = TypeToken(size: 60, weight: .bold, tracking: -1.2, lineHeight: 72)
    static let text = TypeToken(size: 30, weight: .regular, tracking: 0, lineHeight: 40)
    static let name = TypeToken(size: 32, weight: .semibold, tracking: 0, lineHeight: 40)
    static let button = TypeToken(size: 28, weight: .semibold, tracking: 0, lineHeight: 34)
    static let plan = TypeToken(size: 29, weight: .medium, tracking: 0, lineHeight: 38)
    static let price = TypeToken(size: 54, weight: .bold, tracking: -1.08, lineHeight: 66)
    static let detail = TypeToken(size: 26, weight: .regular, tracking: 0, lineHeight: 34)
}

/// **"Help Swiftly grow" on a television**: the icons on the left, the choice on the right. White is where the remote stands.
/// A press buys: the store's own dialog is the confirmation, so there is no second button.
public struct SwiftlySupportTVOffer<ID: Hashable>: View {
    private typealias Metric = SwiftlySupportTVMetric
    private let icons: [Image]
    private let look: SwiftlySupportLook
    private let words: SwiftlySupportWords
    private let plans: [SwiftlySupportOption<ID>]
    private let tips: [SwiftlySupportOption<ID>]
    private let status: String?
    private let locked: Bool
    private let failed: Bool
    private let buy: (ID) -> Void
    private let act: SwiftlySupportActions
    @FocusState private var focus: ID?

    /// - Parameters:
    ///   - icons: the fan's five pictures.
    ///   - look: the look in the middle; the page takes its colour and name.
    ///   - status: what the store says right now (waiting, a notice).
    public init(icons: [Image], look: SwiftlySupportLook, words: SwiftlySupportWords, plans: [SwiftlySupportOption<ID>],
                tips: [SwiftlySupportOption<ID>], status: String?, locked: Bool, failed: Bool, act: SwiftlySupportActions,
                buy: @escaping (ID) -> Void) {
        self.icons = icons; self.look = look; self.words = words; self.plans = plans; self.tips = tips; self.status = status
        self.locked = locked; self.failed = failed; self.act = act; self.buy = buy
    }

    public var body: some View {
        ZStack(alignment: .topLeading) {
            // Real places, no `offset`: a focus section keeps the place without it, and the remote never reached the left
            // button. The left section runs over the whole height, so "left" finds it from every row.
            hero
                .frame(width: 640)
                .padding(.top, Metric.iconsMiddle.y - 140)
                .frame(maxHeight: .infinity, alignment: .top)
                .focusSection()
                .padding(.leading, Metric.iconsMiddle.x - 320)
            choice
                .frame(width: Metric.width, alignment: .leading)
                .padding(.leading, Metric.left)
                .padding(.top, 224)
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
        .disabled(locked)
        .defaultFocus($focus, plans.first?.id)
    }

    private var hero: some View {
        VStack(spacing: 40) {
            fan.frame(height: 280)
            VStack(spacing: 24) {
                Text(verbatim: look.name).partText(Metric.name).foregroundStyle(SwiftlyTokens.Colors.textPrimary.color)
                Button { act.tryLook(look.id) } label: { Text(verbatim: words.tryLook).partText(Metric.button).padding(.horizontal, 24) }
                    .buttonStyle(SwiftlySupportTVStyle(shape: AnyShape(Capsule()), height: Metric.pill, glass: true))
            }
        }
    }

    private var fan: some View {
        ZStack {
            ForEach(icons.indices, id: \.self) { i in
                let step = i - icons.count / 2, far = abs(step)
                let size: CGFloat = far == 0 ? 280 : far == 1 ? 216 : 166
                let way: CGFloat = far == 0 ? 0 : far == 1 ? 130 : 222
                SwiftlyIconTile(icons[i], size: size)
                    .colorMultiply(Color(white: far == 0 ? 1 : far == 1 ? 0.96 : 0.86))
                    .rotationEffect(.degrees(Double(step) * 7))
                    .offset(x: step < 0 ? -way : way)
                    .zIndex(Double(-far))
            }
        }
        .accessibilityHidden(true)
    }

    private var choice: some View {
        VStack(alignment: .leading, spacing: 0) {
            Text(verbatim: words.title).partText(Metric.title).foregroundStyle(SwiftlyTokens.Colors.textPrimary.color)
                .accessibilityAddTraits(.isHeader)
            Text(verbatim: words.text).partText(Metric.text).foregroundStyle(.white.opacity(0.72)).padding(.top, 10)
            if failed {
                VStack(alignment: .leading, spacing: 10) {
                    Text(verbatim: words.problem).partText(Metric.name).foregroundStyle(SwiftlyTokens.Colors.textPrimary.color)
                    Text(verbatim: words.problemText).partText(Metric.detail).foregroundStyle(.white.opacity(0.72))
                    Button(action: act.retry) { Text(verbatim: words.retryLong).partText(Metric.button).padding(.horizontal, 32) }
                        .buttonStyle(SwiftlySupportTVStyle(shape: AnyShape(Capsule()), height: Metric.pill, glass: true))
                        .padding(.top, 14)
                }
                .frame(minHeight: 374, alignment: .topLeading)
                .padding(.top, 46)
                .focusSection()
            } else {
                HStack(spacing: Metric.gap) { ForEach(plans) { tile($0) } }
                    .padding(.top, 46)
                    .focusSection()
                    .accessibilityElement(children: .contain)
                    .accessibilityLabel(Text(verbatim: words.kinds))
                if !tips.isEmpty {
                    HStack(spacing: 24) {
                        Text(verbatim: words.tips).partText(TypeToken(size: 28, weight: .regular, tracking: 0, lineHeight: 36))
                            .foregroundStyle(.white.opacity(0.72))
                            .accessibilityHidden(true)
                        Spacer(minLength: 0)
                        ForEach(tips) { tip in
                            Button { buy(tip.id) } label: {
                                Text(verbatim: tip.price ?? "···").partText(Metric.button).monospacedDigit().lineLimit(1).frame(width: 208)
                            }
                            .buttonStyle(SwiftlySupportTVStyle(shape: AnyShape(Capsule()), height: Metric.pill, glass: true))
                            .focused($focus, equals: tip.id)
                            .disabled(tip.price == nil)
                            .accessibilityLabel(Text(verbatim: "\(words.tips), \(tip.price ?? "")"))
                        }
                    }
                    .padding(.top, 62)
                    .focusSection()
                }
            }
            Text(verbatim: status ?? words.terms)
                .partText(Metric.detail)
                .foregroundStyle(status == nil ? .white.opacity(0.72) : SwiftlyTokens.Colors.textPrimary.color)
                .contentTransition(.opacity)
                .animation(SwiftlyMotion.standard, value: status)
                .padding(.top, 70)
            Button(action: act.restore) { Text(verbatim: words.restore).partText(Metric.button).padding(.horizontal, 24) }
                .buttonStyle(SwiftlySupportTVStyle(shape: AnyShape(Capsule()), height: 60, glass: false))
                // The word stands on the column's edge; its white capsule reaches out when focused.
                .padding(.leading, -24)
                .padding(.top, 6)
                // As wide as the column, so "down" finds it from every price above.
                .frame(maxWidth: .infinity, alignment: .leading)
                .focusSection()
        }
    }

    /// Without a price yet the card takes the remote but not the press: a disabled one would send the page's first focus to
    /// "Look ausprobieren", and it stays there when the price comes.
    private func tile(_ plan: SwiftlySupportOption<ID>) -> some View {
        Button { if plan.price != nil { buy(plan.id) } } label: {
            VStack(alignment: .leading, spacing: 0) {
                Text(verbatim: plan.title).partText(Metric.plan).opacity(0.78)
                Text(verbatim: plan.price ?? "···").partText(Metric.price).monospacedDigit().padding(.top, 20)
                Text(verbatim: plan.detail).partText(Metric.detail).opacity(0.72).padding(.top, 8)
            }
            .lineLimit(1)
            .minimumScaleFactor(0.6)
            .padding(.horizontal, 34)
            .frame(width: plans.count > 2 ? Metric.card.width : (Metric.width - Metric.gap) / 2, alignment: .leading)
        }
        .buttonStyle(SwiftlySupportTVStyle(shape: AnyShape(RoundedRectangle(cornerRadius: 40, style: .continuous)), height: Metric.card.height, glass: false, fill: 0.09))
        .focused($focus, equals: plan.id)
        .accessibilityElement(children: .combine)
        .accessibilityAddTraits(.isButton)
    }
}

/// A button of the thank-you page on a television: the shape of "Abspielen", on the page's light glass.
public struct SwiftlySupportTVButton: View {
    private let title: String
    private let action: () -> Void

    public init(_ title: String, action: @escaping () -> Void) {
        self.title = title; self.action = action
    }

    public var body: some View {
        Button(action: action) { Text(verbatim: title).partText(SwiftlySupportTVMetric.button).padding(.horizontal, 36) }
            .buttonStyle(SwiftlySupportTVStyle(shape: AnyShape(RoundedRectangle(cornerRadius: SwiftlyTVLook.play, style: .continuous)),
                                               height: SwiftlySupportTVMetric.play, glass: true))
    }
}

/// White under the remote, dark words on it; no growth, no shadow.
public struct SwiftlySupportTVStyle: ButtonStyle {
    let shape: AnyShape
    let height: CGFloat
    /// The light glass of small buttons on the page's colour.
    let glass: Bool
    var fill = 0.0

    public func makeBody(configuration: Configuration) -> some View { Face(style: self, configuration: configuration) }

    private struct Face: View {
        let style: SwiftlySupportTVStyle
        let configuration: ButtonStyleConfiguration
        @Environment(\.isFocused) private var focused
        @Environment(\.accessibilityReduceMotion) private var reduceMotion

        var body: some View {
            configuration.label
                .foregroundStyle(focused ? SwiftlyTokens.Colors.surfaceBase.color : SwiftlyTokens.Colors.textPrimary.color)
                .frame(height: style.height)
                .background(.white.opacity(focused ? 0.9 : style.glass ? 0.12 : style.fill), in: style.shape)
                .scaleEffect(configuration.isPressed && !reduceMotion ? SwiftlySupportPressStyle.pressed : 1)
                .animation(SwiftlyMotion.animation(.focus, reduceMotion: reduceMotion), value: focused)
                .animation(SwiftlyMotion.animation(.focus, reduceMotion: reduceMotion), value: configuration.isPressed)
        }
    }
}
#endif
