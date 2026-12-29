import SwiftUI

// "Help Swiftly grow": the offer and the thank-you page, drawn once for Player and Music. Model-free: looks, words, prices
// and the state of the purchase go in, taps come out. A phone shows it as a sheet, a Mac and a wide iPad as a window with
// the icons on the left and the choice on the right (`SwiftlySupportPageMetric.window`).

/// Every word of the page, in the app's language.
public struct SwiftlySupportWords {
    public var title, text, tips, chooser, kinds, tryLook, terms, restore, legal, legalLong, privacy: String
    public var problem, problemText, retry, retryLong: String
    /// `already`: instead of `thanks`, for someone who supports and has not bought just now.
    public var close, thanks, already, thanksText, home, done: String

    public init(title: String, text: String, tips: String, chooser: String, kinds: String, tryLook: String, terms: String,
                restore: String, legal: String, legalLong: String, privacy: String, problem: String, problemText: String,
                retry: String, retryLong: String, close: String, thanks: String, already: String,
                thanksText: String, home: String, done: String) {
        self.title = title; self.text = text; self.tips = tips; self.chooser = chooser; self.kinds = kinds; self.tryLook = tryLook
        self.terms = terms; self.restore = restore; self.legal = legal; self.legalLong = legalLong; self.privacy = privacy
        self.problem = problem; self.problemText = problemText; self.retry = retry; self.retryLong = retryLong
        self.close = close; self.thanks = thanks; self.already = already; self.thanksText = thanksText; self.home = home; self.done = done
    }
}

/// One way to support: a plan with its period, or a tip (no title). `price` nil: the store has not answered yet.
public struct SwiftlySupportOption<ID: Hashable>: Identifiable {
    public let id: ID
    public let title: String
    public let detail: String
    public let price: String?

    public init(id: ID, title: String, detail: String = "", price: String?) {
        self.id = id; self.title = title; self.detail = detail; self.price = price
    }
}

public enum SwiftlySupportPageMetric {
    /// The window over the app on a Mac and a wide iPad.
    public static let window = CGSize(width: 860, height: 530)
    /// From this room on the page is the window.
    public static func isWindow(in room: CGSize) -> Bool { room.width >= window.width + 40 && room.height >= window.height + 40 }
    /// From this height on the phone's page stands whole with its full measures. Lower (a smaller iPhone, a sheet over the
    /// profile's sheet) first the gap under the wheel gives way, then the wheel, so the tips are not cut at the button.
    static let fullScreen: CGFloat = 788
    /// An iPad too narrow for the window (upright): the phone's page as a sheet of its own size, tall enough to stand whole. The
    /// system's own size there is lower and cut the tips.
    public static let sheet = CGSize(width: 560, height: fullScreen)
    public static func isSheet(in room: CGSize) -> Bool { !isWindow(in: room) && room.width >= sheet.width + 80 && room.height >= sheet.height + 80 }
    static func room(_ height: CGFloat) -> (wheel: CGFloat, gap: CGFloat) {
        let missing = max(0, fullScreen - height)
        return (max(100, 150 - max(0, missing - 12)), max(18, 30 - missing))
    }

    static let title = TypeToken(size: 26, weight: .bold, tracking: -0.52, lineHeight: 32)
    static let name = TypeToken(size: 17, weight: .semibold, tracking: 0, lineHeight: 21)
    static let plan = TypeToken(size: 14, weight: .medium, tracking: 0, lineHeight: 17)
    /// On the smallest iPhone the three names share one smaller size, so none is scaled alone.
    static let planNarrow = TypeToken(size: 12, weight: .medium, tracking: 0, lineHeight: 17)
    static let narrowPlans: CGFloat = 340
    static let price = TypeToken(size: 22, weight: .bold, tracking: -0.44, lineHeight: 28)
    static let legal = TypeToken(size: 12, weight: .regular, tracking: 0, lineHeight: 15)
    static let tileFill = 0.06
    static let tileFillHover = 0.09
}

/// **The offer.** Nothing is preselected, nothing is locked, the terms stand on the page.
public struct SwiftlySupportOffer<ID: Hashable, Buy: View>: View {
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @Environment(\.dynamicTypeSize) private var typeSize
    @State private var narrow = false
    private let window: Bool
    private let looks: [SwiftlySupportLook]
    private let wheel: SwiftlyLookWheelState
    private let words: SwiftlySupportWords
    private let plans: [SwiftlySupportOption<ID>]
    private let tips: [SwiftlySupportOption<ID>]
    @Binding private var chosen: ID?
    private let locked: Bool
    private let failed: Bool
    private let notice: String?
    private let icon: SwiftlyPlayerIcon
    private let act: SwiftlySupportActions
    private let buy: Buy

    /// - Parameters:
    ///   - locked: a purchase runs, nothing else may be tapped.
    ///   - failed: the store did not answer.
    ///   - buy: the app's main button with its own words.
    public init(window: Bool, looks: [SwiftlySupportLook], wheel: SwiftlyLookWheelState, words: SwiftlySupportWords,
                plans: [SwiftlySupportOption<ID>], tips: [SwiftlySupportOption<ID>], chosen: Binding<ID?>, locked: Bool, failed: Bool,
                notice: String?, icon: @escaping SwiftlyPlayerIcon, act: SwiftlySupportActions, @ViewBuilder buy: () -> Buy) {
        self.window = window; self.looks = looks; self.wheel = wheel; self.words = words; self.plans = plans; self.tips = tips
        _chosen = chosen; self.locked = locked; self.failed = failed; self.notice = notice; self.icon = icon; self.act = act; self.buy = buy()
    }

    private var look: SwiftlySupportLook { looks[min(wheel.chosen, looks.count - 1)] }

    public var body: some View {
        Group {
            if window {
                HStack(spacing: 0) {
                    hero(148)
                        .frame(width: SwiftlySupportPageMetric.window.width / 2)
                        .frame(maxHeight: .infinity)
                        // One picture first: a clip alone does not reach the icons turned in depth.
                        .compositingGroup()
                        .clipped()
                        .overlay(alignment: .trailing) { Rectangle().fill(.white.opacity(0.07)).frame(width: 1) }
                    VStack(spacing: 0) {
                        ScrollView { choice(.leading).padding(.top, 56) }
                            // The light runs on behind this column: the system's own shade at its top would show as an edge.
                            .swiftlyTopEdgeIsOurs()
                            .scrollIndicators(.hidden)
                            .scrollBounceBehavior(.basedOnSize)
                        footer
                    }
                    .padding(.horizontal, 32)
                    .padding(.bottom, 18)
                }
            } else {
                GeometryReader { geo in
                    let room = SwiftlySupportPageMetric.room(geo.size.height)
                    VStack(spacing: 0) {
                        ScrollView {
                            VStack(spacing: 0) {
                                hero(room.wheel).padding(.top, 36)
                                choice(.center).padding(.top, room.gap).padding(.horizontal, 20)
                            }
                            .padding(.bottom, 8)
                        }
                        .scrollIndicators(.hidden)
                        .scrollBounceBehavior(.basedOnSize)
                        footer.padding(.horizontal, 20).padding(.bottom, 4)
                    }
                }
            }
        }
        .environment(\.swiftlyTextScales, true)
    }

    // MARK: Looks

    private func hero(_ size: CGFloat) -> some View {
        SwiftlySupportHero(looks: looks, wheel: wheel, words: words, size: size, act: act).disabled(locked)
    }

    // MARK: Choice

    private func choice(_ side: HorizontalAlignment) -> some View {
        VStack(alignment: side, spacing: 0) {
            Text(verbatim: words.title)
                .partText(SwiftlySupportPageMetric.title)
                .foregroundStyle(SwiftlyTokens.Colors.textPrimary.color)
                .accessibilityAddTraits(.isHeader)
            Text(verbatim: words.text)
                .partText(SwiftlyLookType.body)
                .foregroundStyle(SwiftlyTokens.Colors.textSecondary.color)
                .padding(.top, 6)
            if failed {
                SwiftlyPlanCard(problem: Text(verbatim: words.problem), detail: Text(verbatim: words.problemText),
                                glyph: icon("icloud.slash", SwiftlyPlanMetric.problemGlyph), retryTitle: Text(verbatim: words.retry),
                                retryLabel: Text(verbatim: words.retryLong), colors: colors, retry: act.retry)
                    .padding(.top, 18)
                    .transition(.opacity)
            }
            Group {
                planTiles.padding(.top, 22)
                if !tips.isEmpty { tipRow.padding(.top, 12) }
            }
            .disabled(locked || failed)
            .accessibilityElement(children: .contain)
            .accessibilityLabel(Text(verbatim: words.kinds))
            if large { smallPrint.padding(.top, 10) }
        }
        .multilineTextAlignment(side == .center ? .center : .leading)
        .frame(maxWidth: .infinity, alignment: side == .center ? .center : .leading)
    }

    private var colors: SwiftlyLookColors { SwiftlyLookColors(accent: look.accent, onAccent: look.onAccent) }
    private var large: Bool { typeSize.isAccessibilitySize }

    private var planTiles: some View {
        let layout = large ? AnyLayout(VStackLayout(spacing: 8)) : AnyLayout(HStackLayout(spacing: 8))
        return layout {
            ForEach(plans) { plan in
                SwiftlySupportTile(option: plan, chosen: chosen == plan.id, narrow: narrow && !large, accent: look.accent, onAccent: look.onAccent,
                                   check: icon("checkmark", 11)) { pick(plan.id) }
            }
        }
        .fixedSize(horizontal: false, vertical: true)
        .onGeometryChange(for: Bool.self) { $0.size.width < SwiftlySupportPageMetric.narrowPlans } action: { narrow = $0 }
    }

    private var tipRow: some View {
        ViewThatFits(in: .horizontal) {
            if !large { HStack(spacing: 8) { tipLabel.fixedSize(); Spacer(minLength: 0); chips.fixedSize() } }
            VStack(alignment: .leading, spacing: 8) { tipLabel; chips }
            VStack(alignment: .leading, spacing: 8) { tipLabel; VStack(spacing: 8) { chipList } }
        }
    }

    private var tipLabel: some View {
        Text(verbatim: words.tips)
            .partText(SwiftlySupportPageMetric.plan)
            .foregroundStyle(SwiftlyTokens.Colors.textSecondary.color)
            .padding(.leading, 4)
            .accessibilityHidden(true)
    }

    private var chips: some View { HStack(spacing: 8) { chipList } }

    private var chipList: some View {
        ForEach(tips) { tip in
            SwiftlySupportChip(price: tip.price, label: words.tips, chosen: chosen == tip.id, accent: look.accent) { pick(tip.id) }
        }
    }

    private func pick(_ id: ID) {
        withAnimation(SwiftlyMotion.resolve(SwiftlyMotion.select, reduceMotion: reduceMotion)) { chosen = id }
        act.picked()
    }

    // MARK: Purchase

    private var footer: some View {
        VStack(spacing: 0) {
            if let notice {
                Text(verbatim: notice)
                    .partText(SwiftlyLookType.caption)
                    .foregroundStyle(SwiftlyTokens.Colors.textSecondary.color)
                    .multilineTextAlignment(.center)
                    .fixedSize(horizontal: false, vertical: true)
                    .padding(.top, 10)
                    .transition(.opacity)
            }
            buy.padding(.top, 14)
            if !large { smallPrint }
        }
        .frame(maxWidth: .infinity)
        .padding(.bottom, large ? 10 : 0)
        .animation(SwiftlyMotion.resolve(SwiftlyMotion.standard, reduceMotion: reduceMotion), value: notice)
    }

    /// Terms and links, under the button. At accessibility text sizes they scroll with the page, so the prices keep their room.
    private var smallPrint: some View {
        VStack(spacing: 0) {
            Text(verbatim: words.terms)
                .partText(SwiftlySupportPageMetric.legal)
                .foregroundStyle(SwiftlyTokens.Colors.textTertiary.color)
                .multilineTextAlignment(.center)
                .fixedSize(horizontal: false, vertical: true)
                .padding(.top, 12)
            ViewThatFits(in: .horizontal) {
                HStack(spacing: 7) { link(words.restore, act.restore); dot; link(words.legal, label: words.legalLong, act.terms); dot; link(words.privacy, act.privacy) }
                VStack(spacing: 0) { link(words.restore, act.restore); link(words.legal, label: words.legalLong, act.terms); link(words.privacy, act.privacy) }
            }
        }
        .frame(maxWidth: .infinity)
    }

    private var dot: some View {
        Text(verbatim: "·").partText(SwiftlySupportPageMetric.legal).foregroundStyle(SwiftlyTokens.Colors.textTertiary.color).accessibilityHidden(true)
    }

    private func link(_ title: String, label: String? = nil, _ action: @escaping () -> Void) -> some View {
        Button(action: action) {
            Text(verbatim: title)
                .partText(SwiftlySupportPageMetric.legal)
                .foregroundStyle(SwiftlyTokens.Colors.textSecondary.color)
                .frame(minHeight: 36)
                .contentShape(Rectangle())
        }
        .buttonStyle(SwiftlySupportPressStyle())
        .disabled(locked)
        .accessibilityLabel(Text(verbatim: label ?? title))
    }
}

/// The looks on the page: the wheel, the name in its middle, "Look ausprobieren".
private struct SwiftlySupportHero: View {
    let looks: [SwiftlySupportLook]
    let wheel: SwiftlyLookWheelState
    let words: SwiftlySupportWords
    let size: CGFloat
    let act: SwiftlySupportActions

    private var look: SwiftlySupportLook { looks[min(wheel.chosen, looks.count - 1)] }

    var body: some View {
        VStack(spacing: 10) {
            SwiftlyLookWheel(looks: looks, state: wheel, size: size, label: Text(verbatim: words.chooser), changed: act.leafed)
            Text(verbatim: look.name)
                .partText(SwiftlySupportPageMetric.name)
                .foregroundStyle(SwiftlyTokens.Colors.textPrimary.color)
                .accessibilityHidden(true)
            Button { act.tryLook(look.id) } label: {
                Text(verbatim: words.tryLook)
                    .partText(SwiftlyLookType.labelStrong)
                    .foregroundStyle(SwiftlyTokens.Colors.textPrimary.color)
                    .padding(.horizontal, 14)
                    .frame(minHeight: 32)
                    .background(.white.opacity(0.1), in: Capsule())
                    // 44 to hit, 32 to see.
                    .padding(.vertical, 6)
                    .contentShape(Rectangle())
            }
            .buttonStyle(SwiftlySupportPressStyle())
            .padding(.vertical, -6)
        }
    }
}

#if !os(tvOS)
/// What stands in the place of the code while the page asks for one, shows one, or could not get one.
public enum SwiftlySupportCodeState: Equatable {
    case asking
    /// `code`: to type, `ABCD-EFGH`; `picture`: the QR code, one pixel per module.
    case shown(code: String, picture: CGImage)
    case failed(String)
}

/// **The page on a device without a store**: a code for the phone instead of the plans. The same window or sheet.
public struct SwiftlySupportCodeOffer: View {
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    private let window: Bool
    private let looks: [SwiftlySupportLook]
    private let wheel: SwiftlyLookWheelState
    private let words: SwiftlySupportWords
    private let scan: String
    private let state: SwiftlySupportCodeState
    private let act: SwiftlySupportActions
    @ScaledMetric(relativeTo: .title) private var codeSize: CGFloat = 26

    /// - Parameter scan: the one sentence under the title. `act.retry` asks for a new code.
    public init(window: Bool, looks: [SwiftlySupportLook], wheel: SwiftlyLookWheelState, words: SwiftlySupportWords, scan: String,
                state: SwiftlySupportCodeState, act: SwiftlySupportActions) {
        self.window = window; self.looks = looks; self.wheel = wheel; self.words = words; self.scan = scan; self.state = state; self.act = act
    }

    public var body: some View {
        Group {
            if window {
                HStack(spacing: 0) {
                    SwiftlySupportHero(looks: looks, wheel: wheel, words: words, size: 148, act: act)
                        .frame(width: SwiftlySupportPageMetric.window.width / 2)
                        .frame(maxHeight: .infinity)
                        // One picture first: a clip alone does not reach the icons turned in depth.
                        .compositingGroup()
                        .clipped()
                        .overlay(alignment: .trailing) { Rectangle().fill(.white.opacity(0.07)).frame(width: 1) }
                    ScrollView { pairing.padding(.top, 56).padding(.bottom, 32) }
                        .swiftlyTopEdgeIsOurs()
                        .scrollIndicators(.hidden)
                        .scrollBounceBehavior(.basedOnSize)
                        .padding(.horizontal, 32)
                }
            } else {
                ScrollView {
                    VStack(spacing: 30) {
                        SwiftlySupportHero(looks: looks, wheel: wheel, words: words, size: 104, act: act)
                        pairing.padding(.horizontal, 20)
                    }
                    .padding(.top, 36)
                    .padding(.bottom, 20)
                }
                .scrollIndicators(.hidden)
                .scrollBounceBehavior(.basedOnSize)
            }
        }
        .environment(\.swiftlyTextScales, true)
    }

    private var pairing: some View {
        VStack(spacing: 0) {
            Text(verbatim: words.title)
                .partText(SwiftlySupportPageMetric.title)
                .foregroundStyle(SwiftlyTokens.Colors.textPrimary.color)
                .accessibilityAddTraits(.isHeader)
            Text(verbatim: scan)
                .partText(SwiftlyLookType.body)
                .foregroundStyle(SwiftlyTokens.Colors.textSecondary.color)
                .fixedSize(horizontal: false, vertical: true)
                .padding(.top, 6)
            // The place of the code stays, so nothing jumps when it comes or is replaced.
            place
                .frame(width: Self.side, height: Self.side)
                .padding(.top, 22)
            Text(verbatim: code ?? " ")
                .font(.system(size: codeSize, weight: .semibold, design: .monospaced))
                .foregroundStyle(SwiftlyTokens.Colors.textPrimary.color)
                .textSelection(.enabled)
                .padding(.top, 16)
                .accessibilityHidden(code == nil)
                .accessibilityLabel(Text(verbatim: (code ?? "").map(String.init).joined(separator: " ")))
        }
        .multilineTextAlignment(.center)
        .frame(maxWidth: .infinity)
        .animation(SwiftlyMotion.resolve(SwiftlyMotion.standard, reduceMotion: reduceMotion), value: state)
    }

    private static let side: CGFloat = 212

    private var code: String? { if case let .shown(code, _) = state { code } else { nil } }

    @ViewBuilder private var place: some View {
        switch state {
        case .asking:
            RoundedRectangle(cornerRadius: SwiftlyCorner.area, style: .continuous).fill(.white.opacity(SwiftlySupportPageMetric.tileFill))
        case let .shown(_, picture):
            Image(decorative: picture, scale: 1)
                .interpolation(.none)
                .resizable()
                // The white border belongs to the code; without it a camera reads poorly on a dark ground.
                .padding(16)
                .background(.white, in: RoundedRectangle(cornerRadius: SwiftlyCorner.area, style: .continuous))
                .transition(.opacity)
        case let .failed(why):
            VStack(spacing: 14) {
                Text(verbatim: why)
                    .partText(SwiftlyLookType.body)
                    .foregroundStyle(SwiftlyTokens.Colors.textSecondary.color)
                    .minimumScaleFactor(0.8)
                Button(action: act.retry) {
                    Text(verbatim: words.retry)
                        .partText(SwiftlyLookType.labelStrong)
                        .foregroundStyle(SwiftlyTokens.Colors.textPrimary.color)
                        .padding(.horizontal, 14)
                        .frame(minHeight: 32)
                        .background(.white.opacity(0.1), in: Capsule())
                        .padding(.vertical, 6)
                        .contentShape(Rectangle())
                }
                .buttonStyle(SwiftlySupportPressStyle())
            }
            .transition(.opacity)
        }
    }
}
#endif

/// What the offer hands back.
public struct SwiftlySupportActions {
    public var tryLook: (String) -> Void
    public var leafed, picked, retry, restore, terms, privacy: () -> Void

    public init(tryLook: @escaping (String) -> Void, leafed: @escaping () -> Void, picked: @escaping () -> Void,
                retry: @escaping () -> Void, restore: @escaping () -> Void, terms: @escaping () -> Void, privacy: @escaping () -> Void) {
        self.tryLook = tryLook; self.leafed = leafed; self.picked = picked; self.retry = retry
        self.restore = restore; self.terms = terms; self.privacy = privacy
    }
}

/// A plan: its name, the price, the period, a ring that fills when it is chosen.
struct SwiftlySupportTile<ID: Hashable>: View {
    @Environment(\.dynamicTypeSize) private var typeSize
    let option: SwiftlySupportOption<ID>
    let chosen: Bool
    var narrow = false
    let accent: Color
    let onAccent: Color
    let check: Image
    let action: () -> Void
    @State private var hovering = false

    var body: some View {
        let shape = RoundedRectangle(cornerRadius: 20, style: .continuous)
        Button(action: action) {
            VStack(alignment: .leading, spacing: 0) {
                Text(verbatim: option.title)
                    .partText(narrow ? SwiftlySupportPageMetric.planNarrow : SwiftlySupportPageMetric.plan)
                    .foregroundStyle(SwiftlyTokens.Colors.textSecondary.color)
                    .lineLimit(1).minimumScaleFactor(0.75)
                    .padding(.trailing, 22)
                Spacer(minLength: 9)
                if let price = option.price {
                    Text(verbatim: price)
                        .partText(SwiftlySupportPageMetric.price)
                        .monospacedDigit()
                        .foregroundStyle(SwiftlyTokens.Colors.textPrimary.color)
                        .lineLimit(1).minimumScaleFactor(0.6)
                        .transition(.opacity)
                } else {
                    SwiftlySkeletonBar(width: 64, height: 22).padding(.vertical, 3)
                }
                Text(verbatim: option.detail)
                    .partText(SwiftlyLookType.caption)
                    .foregroundStyle(SwiftlyTokens.Colors.textTertiary.color)
                    .lineLimit(1).minimumScaleFactor(0.75)
                    .padding(.top, 2)
            }
            .padding(.vertical, 15)
            .padding(.horizontal, 13)
            .frame(maxWidth: .infinity, minHeight: 112, alignment: .leading)
            .background(.white.opacity(hovering ? SwiftlySupportPageMetric.tileFillHover : SwiftlySupportPageMetric.tileFill), in: shape)
            .overlay { shape.strokeBorder(accent, lineWidth: 2).opacity(chosen ? 1 : 0) }
            .overlay(alignment: .topTrailing) { ring.padding(12) }
            .contentShape(shape)
        }
        .buttonStyle(SwiftlySupportPressStyle())
        #if !os(tvOS)
        .onHover { hovering = $0 }
        #endif
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(Text(verbatim: [option.title, option.price ?? "", option.detail].filter { !$0.isEmpty }.joined(separator: ", ")))
        .accessibilityAddTraits(chosen ? [.isButton, .isSelected] : .isButton)
    }

    private var ring: some View {
        ZStack {
            Circle().strokeBorder(.white.opacity(0.26), lineWidth: 1.5).opacity(chosen ? 0 : 1)
            check
                .partDrawnText(11, weight: .extrabold)
                .foregroundStyle(onAccent)
                .frame(width: 20, height: 20)
                .background(accent, in: Circle())
                .opacity(chosen ? 1 : 0)
        }
        .frame(width: 20, height: 20)
    }
}

/// A tip: only its price.
struct SwiftlySupportChip: View {
    let price: String?
    let label: String
    let chosen: Bool
    let accent: Color
    let action: () -> Void
    @State private var hovering = false

    var body: some View {
        let shape = RoundedRectangle(cornerRadius: 14, style: .continuous)
        Button(action: action) {
            Group {
                if let price {
                    Text(verbatim: price).partText(SwiftlySupportHintMetric.button).monospacedDigit().lineLimit(1)
                        .foregroundStyle(SwiftlyTokens.Colors.textPrimary.color)
                } else {
                    SwiftlySkeletonBar(width: 40, height: 10)
                }
            }
            .padding(.horizontal, 12)
            .frame(maxWidth: .infinity, minHeight: 44)
            .background(.white.opacity(hovering ? SwiftlySupportPageMetric.tileFillHover : SwiftlySupportPageMetric.tileFill), in: shape)
            .overlay { shape.strokeBorder(accent, lineWidth: 2).opacity(chosen ? 1 : 0) }
            .contentShape(shape)
        }
        .buttonStyle(SwiftlySupportPressStyle())
        #if !os(tvOS)
        .onHover { hovering = $0 }
        #endif
        .accessibilityLabel(Text(verbatim: "\(label), \(price ?? "")"))
        .accessibilityAddTraits(chosen ? [.isButton, .isSelected] : .isButton)
    }
}

/// **Thank you**: a cinema ticket with the supporter's name (`SwiftlyTicketStage`), then the words and the buttons. In a window
/// and on a television the ticket stands on the left like the icons of the offer, on a phone above the words.
public struct SwiftlySupportThanks<Buttons: View>: View {
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @Environment(\.swiftlyTicketStill) private var still
    private let window: Bool
    private let looks: [SwiftlySupportLook]
    private let ticket: SwiftlyTicket
    private let title: String
    private let text: String
    private let buttons: Buttons
    /// The look whose colour the ticket has (or is turning to), counted on past the last one.
    @State private var look: Int
    @State private var turned: (at: Date, way: Double)?
    @State private var start: Date?
    /// The ticket may be turned; on a television the remote reaches it from here on.
    @State private var ready = false
    #if os(tvOS)
    @FocusState private var marked: Bool
    #endif
    /// Everything larger for ten feet.
    private static var far: CGFloat {
        #if os(tvOS)
        1.8
        #else
        1
        #endif
    }

    /// - Parameter chosen: the look the ticket starts in.
    public init(window: Bool, looks: [SwiftlySupportLook], chosen: Int, ticket: SwiftlyTicket, title: String, text: String,
                @ViewBuilder buttons: () -> Buttons) {
        self.window = window; self.looks = looks; self.ticket = ticket; self.title = title; self.text = text; self.buttons = buttons()
        _look = State(initialValue: chosen)
    }

    /// A picture of the turned ticket shows the next look at once.
    private var shown: Int { still?.turned == true ? look + 1 : look }

    private func color(_ look: Int) -> Color { looks[(look % looks.count + looks.count) % looks.count].accent }

    public var body: some View {
        Group {
            if window {
                HStack(spacing: 0) {
                    stage.frame(maxWidth: .infinity)
                    VStack(alignment: .leading, spacing: 32 * Self.far) {
                        words(.leading)
                        row
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(.trailing, 32 * Self.far)
                }
            } else {
                VStack(spacing: 0) {
                    stage
                    words(.center).padding(.top, 24)
                    row.padding(.top, 34)
                }
                .padding(.horizontal, 20)
                .padding(.bottom, 4)
            }
        }
        #if !os(tvOS)
        .environment(\.swiftlyTextScales, true)
        #endif
        .background { glow }
        .task {
            start = .now
            try? await Task.sleep(for: .seconds(reduceMotion ? 0.6 : SwiftlyTicketTime.ready))
            ready = !Task.isCancelled
        }
    }

    @ViewBuilder private var stage: some View {
        #if os(tvOS)
        Button { turn(1) } label: { ticketStage(marked: marked) }
            .buttonStyle(SwiftlyTicketPress())
            .focused($marked)
            .disabled(!ready)
        #else
        ticketStage(marked: false)
        #endif
    }

    private func ticketStage(marked: Bool) -> some View {
        SwiftlyTicketStage(ticket: ticket, color: color(shown), before: color(look - 1), start: start, turned: turned,
                           unit: Self.far, marked: marked, turn: turn)
    }

    /// One look further, whatever the side; not before the ticket stands, and one turn after the other.
    private func turn(_ way: Double) {
        guard ready, turned.map({ Date.now.timeIntervalSince($0.at) > SwiftlyTicketTime.turn }) ?? true else { return }
        turned = (.now, way)
        look += 1
    }

    private func words(_ side: HorizontalAlignment) -> some View {
        VStack(alignment: side, spacing: 6 * Self.far) {
            Text(verbatim: title)
                .partText(SwiftlyTicketMetric.title)
                .lineLimit(2)
                .minimumScaleFactor(0.5)
                .foregroundStyle(SwiftlyTokens.Colors.textPrimary.color)
                .accessibilityAddTraits(.isHeader)
            Text(verbatim: text)
                .partText(SwiftlyTicketMetric.text)
                .foregroundStyle(SwiftlyTokens.Colors.textSecondary.color)
                .fixedSize(horizontal: false, vertical: true)
        }
        .multilineTextAlignment(side == .center ? .center : .leading)
        #if os(tvOS)
        // Only the words grow; the buttons have a television's sizes already.
        .environment(\.swiftlyTypeScale, Self.far)
        #endif
        .modifier(SwiftlyTicketArrival(start: start, after: SwiftlyTicketTime.words, unit: Self.far))
    }

    private var row: some View {
        Group {
            #if os(tvOS)
            HStack(spacing: 24) { buttons }
            #else
            VStack(spacing: 8) { buttons }
            #endif
        }
        .modifier(SwiftlyTicketArrival(start: start, after: SwiftlyTicketTime.buttons, unit: Self.far))
    }

    /// The ticket's colour from the top of the page.
    private var glow: some View {
        GeometryReader { geo in
            let height = geo.size.height * 0.62, color = color(shown)
            EllipticalGradient(stops: [.init(color: color, location: 0), .init(color: color.opacity(0), location: 0.75)],
                               center: .center, startRadiusFraction: 0, endRadiusFraction: 0.5)
                .frame(width: geo.size.width * 1.8, height: height * 2)
                .position(x: geo.size.width / 2, y: 0)
                .frame(width: geo.size.width, height: height)
                .clipped()
                .opacity(0.26)
                .animation(SwiftlyMotion.Support.ticketGlow.delay(reduceMotion ? 0 : 0.34), value: look)
        }
        .ignoresSafeArea()
        .allowsHitTesting(false)
        .accessibilityHidden(true)
    }
}

/// Words and buttons rise into place once the ticket stands.
private struct SwiftlyTicketArrival: ViewModifier {
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @Environment(\.swiftlyTicketStill) private var still
    let start: Date?
    let after: Double
    let unit: CGFloat
    /// A television needs a place for the remote from the first moment (Back closes the page): never quite 0 there.
    private static var least: Double {
        #if os(tvOS)
        0.02
        #else
        0
        #endif
    }

    func body(content: Content) -> some View {
        let there = reduceMotion && still == nil ? 1 : still.map { SwiftlyTicketTime.out(($0.seconds - after) / 0.6) } ?? (start == nil ? 0 : 1)
        content
            .opacity(max(there, Self.least))
            .offset(y: (1 - there) * 18 * unit)
            .animation(reduceMotion || still != nil ? nil : SwiftlyMotion.Support.ticketWords.delay(after), value: start == nil)
    }
}

#if os(tvOS)
/// The ticket shows the remote itself (a white rim); the system's own growing plate would lie around the whole half of the page.
private struct SwiftlyTicketPress: ButtonStyle {
    func makeBody(configuration: Configuration) -> some View { configuration.label }
}
#endif

/// **The page around offer and thank-you**: the ground, the light of the look in the middle, the change between the two.
public struct SwiftlySupportStage<Offer: View, Thanks: View>: View {
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    private let window: Bool
    private let looks: [SwiftlySupportLook]
    private let wheel: SwiftlyLookWheelState
    private let done: Bool
    private let offer: Offer
    private let thanks: Thanks

    public init(window: Bool, looks: [SwiftlySupportLook], wheel: SwiftlyLookWheelState, done: Bool,
                @ViewBuilder offer: () -> Offer, @ViewBuilder thanks: () -> Thanks) {
        self.window = window; self.looks = looks; self.wheel = wheel; self.done = done; self.offer = offer(); self.thanks = thanks()
    }

    public var body: some View {
        ZStack(alignment: .topLeading) {
            SwiftlyTokens.Colors.surfaceBase.color.ignoresSafeArea()
            #if os(tvOS)
            let look = looks[wheel.chosen]
            RadialGradient(colors: [look.accent.opacity(0.32), look.accent.opacity(0)], center: UnitPoint(x: 0.21, y: 0.26), startRadius: 0, endRadius: 1000)
                .ignoresSafeArea()
                .opacity(done ? 0 : 1)
            #else
            SwiftlySupportGlow(looks: looks, place: wheel.place, span: window ? 0.5 : 1)
                .frame(maxWidth: .infinity)
                .frame(height: window ? 420 : 330)
                .ignoresSafeArea()
                // The thank-you page has the light of its ticket.
                .opacity(done ? 0 : 1)
            #endif
            if done {
                thanks.transition(.opacity)
            } else {
                offer.transition(reduceMotion ? .opacity : .opacity.combined(with: .scale(scale: 0.985)))
            }
        }
        .animation(SwiftlyMotion.resolve(SwiftlyMotion.Support.turn, reduceMotion: reduceMotion), value: done)
    }
}
