import SwiftUI

// One card family for the support offer ("Plan"): the plan tile (label, price, terms, a choice indicator), the tip
// chip, the "App Store does not answer" card, the supporter status card and the quiet ask card at the end of the home
// page. Surface, radius, ring, type and the choice animation are written once; a page never draws these itself.
// Model-free: texts, prices and the look's colours go in, taps come out. The device only scales the TV set.

/// What the card is.
public enum SwiftlyPlanCardMode: Sendable, Equatable {
    /// A plan: name (and a badge), the price, the terms. A radio choice.
    case plan
    /// A tip as a capsule with its price. A radio choice.
    case tip
    /// The store did not answer: what happened, one way to try again.
    case problem
    /// What kind of supporter you are: a glyph on a glow, a line, a sentence.
    case status
    /// The quiet ask: a text block and the buttons under it, on the card surface.
    case ask
    /// One line of the intro: a small glyph on a raised square, a sentence.
    case fact
}

/// Sizes of the family that pages lay out around (gaps of the offer, the thank-you page, the ask).
public enum SwiftlyPlanMetric {
    // Plan tile.
    public static let tilePadding: CGFloat = 14
    public static let tileMinHeight: CGFloat = 64
    public static let tileRadius = SwiftlyTokens.Radius.control
    public static let ringWidth: CGFloat = 2
    public static let indicator: CGFloat = 20
    public static let indicatorLine: CGFloat = 1.5
    public static let indicatorGlyph: CGFloat = 10
    public static let indicatorInset = SwiftlyTokens.Spacing.md
    public static let priceTop = SwiftlyTokens.Spacing.sm
    public static let detailTop: CGFloat = 1
    public static let skeletonPrice = CGSize(width: 64, height: 22)
    public static let skeletonDetail = CGSize(width: 48, height: 10)
    public static let skeletonPriceTop: CGFloat = 10
    public static let titleGap: CGFloat = 6
    // Tip chip.
    public static let tipHeight: CGFloat = 40
    public static let skeletonTip = CGSize(width: 34, height: 10)
    // Problem card.
    public static let problemGap = SwiftlyTokens.Spacing.md
    public static let problemGlyph: CGFloat = 20
    public static let problemGlyphField: CGFloat = 22
    public static let problemCaptionGap: CGFloat = 2
    public static let problemPadV = SwiftlyTokens.Spacing.sm
    public static let problemPadLeading: CGFloat = 14
    public static let problemPadTrailing = SwiftlyTokens.Spacing.sm
    public static let retryPadH: CGFloat = 14
    public static let retryHeight: CGFloat = 36
    // Status card.
    public static let statusPad: CGFloat = 14
    public static let statusDisc: CGFloat = 44
    public static let statusGlyph: CGFloat = 18
    public static let statusLineGap: CGFloat = 3
    // Ask card.
    public static let askPad: CGFloat = 18
    public static let askGap = SwiftlyTokens.Spacing.md
    public static let askLineGap = SwiftlyTokens.Spacing.xs
    public static let askButtonsTop = SwiftlyTokens.Spacing.lg
    public static let askButtonsGap: CGFloat = 10

    // Offer page layout (the sheet around the cards).
    public static let offerHeroTop: CGFloat = 44
    public static let offerTitleGap: CGFloat = 6
    public static let offerTitleTop: CGFloat = 22
    public static let offerProblemTop: CGFloat = 18
    public static let offerPlansTop = SwiftlyTokens.Spacing.page
    public static let offerTipsTop: CGFloat = 10
    public static let offerBottom = SwiftlyTokens.Spacing.md
    public static let plansGap: CGFloat = 10
    public static let tipsGap = SwiftlyTokens.Spacing.sm
    public static let tipsLeadLabel: CGFloat = 2
    public static let footerTop: CGFloat = 14
    public static let footerBottom: CGFloat = 10
    public static let footerGap = SwiftlyTokens.Spacing.sm
    public static let legalTop: CGFloat = 2
    public static let legalGap = SwiftlyTokens.Spacing.xs
    public static let legalHeight: CGFloat = 32
    public static let waitGap: CGFloat = 6
    public static let dot: CGFloat = 5
    // Thank-you page layout.
    public static let thanksSide: CGFloat = 26
    public static let thanksTop: CGFloat = 100
    public static let thanksIcon: CGFloat = 104
    public static let thanksIconCorner: CGFloat = 23.4
    public static let thanksHug: CGFloat = 4
    public static let thanksTitleTop: CGFloat = 26
    public static let thanksTitleBottom = SwiftlyTokens.Spacing.sm
    public static let thanksNoteTop: CGFloat = 18
    public static let thanksNoteSide = SwiftlyTokens.Spacing.xs
    public static let thanksButtonsGap = SwiftlyTokens.Spacing.sm
    public static let thanksHugDuration: Double = SwiftlyLook.Motion.thanksHug.duration
    // Intro sheet layout.
    public static let introGap: CGFloat = 14
    public static let introHeart: CGFloat = 28
    public static let introDisc: CGFloat = 60
    public static let introFactsGap = SwiftlyTokens.Spacing.md
    public static let introFactsTop = SwiftlyTokens.Spacing.xs
    public static let introButtonsGap: CGFloat = 10
    public static let introTop: CGFloat = 30
    public static let introBottom = SwiftlyTokens.Spacing.md
    public static let factField: CGFloat = 32
    public static let factGlyph: CGFloat = 14
    public static let factTextTop: CGFloat = 5

    /// The animation for choosing a plan or a tip: the selection spring without overshoot (the check no longer pops);
    /// a short fade where motion is reduced.
    public static func choiceAnimation(reduced: Bool, fallback: Animation) -> Animation {
        reduced ? fallback : SwiftlyMotion.select
    }

    /// The loops of the thank-you page stand still when motion is reduced or a gate run compares two still frames.
    public static func hugAnimation() -> Animation {
        SwiftlyMotion.loop(SwiftlyLook.Motion.thanksHug)
    }

    /// Whether a choice may be made: prices are shown and no purchase is running.
    public static func canChoose(pricesShown: Bool, purchasing: Bool) -> Bool { pricesShown && !purchasing }

    /// Whether the buy button is ready: something is chosen, prices are shown, no purchase is running.
    public static func canBuy(hasChoice: Bool, pricesShown: Bool, purchasing: Bool) -> Bool {
        hasChoice && pricesShown && !purchasing
    }

    /// The brightness of one of the three waiting dots at a time (seconds). Each dot lags the one before by 0.2 s in a
    /// 1.2 s cycle; the peak is 1, the low 0.2. Still dots stand at 0.6.
    public static func dotOpacity(index: Int, time: Double, reduced: Bool) -> Double {
        if reduced { return 0.6 }
        let cycle = 1.2
        let phase = (time / cycle - Double(index) * 0.2 / cycle).truncatingRemainder(dividingBy: 1)
        let wrapped = phase < 0 ? phase + 1 : phase
        return 0.2 + 0.8 * (1 - abs(wrapped * 2 - 1))
    }
}

/// One card of the support offer. One init per mode.
public struct SwiftlyPlanCard: View {
    @Environment(\.swiftlyTypeface) private var typeface
    private let device = SwiftlyDevice.current

    private let mode: SwiftlyPlanCardMode
    private let colors: SwiftlyLookColors
    private let title: Text?
    private let badge: Text?
    private let detail: Text?
    private let price: String?
    private let chosen: Bool
    private let glyph: Image?
    private let check: Image
    private let retryTitle: Text?
    private let retryLabel: Text?
    private let accessibility: Text?
    private let text: AnyView?
    private let actions: AnyView?
    private let action: (() -> Void)?

    private init(mode: SwiftlyPlanCardMode, colors: SwiftlyLookColors, title: Text? = nil, badge: Text? = nil,
                 detail: Text? = nil, price: String? = nil, chosen: Bool = false, glyph: Image? = nil,
                 retryTitle: Text? = nil, retryLabel: Text? = nil, accessibility: Text? = nil, check: Image = Image(systemName: "checkmark"),
                 text: AnyView? = nil, actions: AnyView? = nil, action: (() -> Void)? = nil) {
        self.mode = mode; self.colors = colors; self.title = title; self.badge = badge; self.detail = detail
        self.price = price; self.chosen = chosen; self.glyph = glyph; self.retryTitle = retryTitle
        self.check = check; self.retryLabel = retryLabel; self.accessibility = accessibility; self.text = text; self.actions = actions
        self.action = action
    }

    /// A plan tile. `price` nil means the prices are not in yet: bars of the price's size stand in.
    public init(plan title: Text, badge: Text? = nil, detail: Text, price: String?, chosen: Bool, check: Image,
                colors: SwiftlyLookColors, action: @escaping () -> Void) {
        self.init(mode: .plan, colors: colors, title: title, badge: badge, detail: detail, price: price, chosen: chosen,
                  check: check, action: action)
    }

    /// A tip chip. `label` is what VoiceOver reads before the price.
    public init(tip price: String?, label: Text, chosen: Bool, colors: SwiftlyLookColors, action: @escaping () -> Void) {
        self.init(mode: .tip, colors: colors, price: price, chosen: chosen, accessibility: label, action: action)
    }

    /// The store did not answer.
    public init(problem title: Text, detail: Text, glyph: Image, retryTitle: Text, retryLabel: Text,
                colors: SwiftlyLookColors, retry: @escaping () -> Void) {
        self.init(mode: .problem, colors: colors, title: title, detail: detail, glyph: glyph, retryTitle: retryTitle,
                  retryLabel: retryLabel, action: retry)
    }

    /// The supporter status.
    public init(status title: Text, detail: Text, glyph: Image, colors: SwiftlyLookColors) {
        self.init(mode: .status, colors: colors, title: title, detail: detail, glyph: glyph)
    }

    /// The quiet ask: texts on top, the buttons under them.
    public init<Texts: View, Buttons: View>(ask colors: SwiftlyLookColors, @ViewBuilder texts: () -> Texts,
                                            @ViewBuilder buttons: () -> Buttons) {
        self.init(mode: .ask, colors: colors, text: AnyView(texts()), actions: AnyView(buttons()))
    }

    /// One fact of the intro. `accented` turns the glyph to the look's accent.
    public init(fact glyph: Image, text: Text, accented: Bool, colors: SwiftlyLookColors) {
        self.init(mode: .fact, colors: colors, title: text, chosen: accented, glyph: glyph)
    }

    public var body: some View {
        Group {
            switch mode {
            case .fact: fact
            case .plan: plan
            case .tip: tip
            case .problem: problem
            case .status: status
            case .ask: ask
            }
        }
        .environment(\.swiftlyTextScales, true)
    }

    // MARK: Plan

    private var plan: some View {
        let shape = RoundedRectangle(cornerRadius: SwiftlyPlanMetric.tileRadius, style: .continuous)
        return Button { action?() } label: {
            VStack(alignment: .leading, spacing: 0) {
                HStack(spacing: SwiftlyPlanMetric.titleGap) {
                    lookIf(title) { $0.partText(SwiftlyLookType.label).foregroundStyle(colors.quiet) }
                    lookIf(badge) { $0.partText(SwiftlyLookType.label).foregroundStyle(colors.accent) }
                }
                .lineLimit(1)
                if let price {
                    Text(verbatim: price)
                        .partText(SwiftlyLookType.price)
                        .monospacedDigit()
                        .foregroundStyle(colors.text)
                        .padding(.top, SwiftlyPlanMetric.priceTop)
                        .transition(.opacity)
                    lookIf(detail) {
                        $0.partText(SwiftlyLookType.small)
                            .foregroundStyle(colors.veryQuiet)
                            .fixedSize(horizontal: false, vertical: true)
                            .padding(.top, SwiftlyPlanMetric.detailTop)
                            .transition(.opacity)
                    }
                } else {
                    SwiftlySkeletonBar(width: SwiftlyPlanMetric.skeletonPrice.width, height: SwiftlyPlanMetric.skeletonPrice.height)
                        .padding(.top, SwiftlyPlanMetric.skeletonPriceTop)
                    SwiftlySkeletonBar(width: SwiftlyPlanMetric.skeletonDetail.width, height: SwiftlyPlanMetric.skeletonDetail.height)
                        .padding(.top, SwiftlyPlanMetric.priceTop)
                }
            }
            .frame(maxWidth: .infinity, minHeight: SwiftlyPlanMetric.tileMinHeight, maxHeight: .infinity, alignment: .topLeading)
            .padding(SwiftlyPlanMetric.tilePadding)
            .background(colors.surface, in: shape)
            .overlay { shape.strokeBorder(colors.accent, lineWidth: chosen ? SwiftlyPlanMetric.ringWidth : 0) }
            .overlay(alignment: .topTrailing) { indicator.padding(SwiftlyPlanMetric.indicatorInset) }
            .contentShape(Rectangle())
        }
        .buttonStyle(SwiftlyTileButtonStyle())
        .accessibilityElement(children: .combine)
        .accessibilityAddTraits(chosen ? [.isButton, .isSelected] : .isButton)
    }

    /// An empty ring, or the accent check. The two cross-fade.
    private var indicator: some View {
        ZStack {
            Circle()
                .strokeBorder(colors.text.opacity(SwiftlyTokens.State.planIndicatorEdge), lineWidth: SwiftlyPlanMetric.indicatorLine)
                .opacity(chosen ? 0 : 1)
            if chosen {
                check
                    .partFont(SwiftlyLookType.glyph(SwiftlyPlanMetric.indicatorGlyph, weight: .extrabold))
                    .foregroundStyle(colors.onAccent)
                    .frame(width: SwiftlyPlanMetric.indicator, height: SwiftlyPlanMetric.indicator)
                    .background(colors.accent, in: Circle())
                    // Fades in where the ring fades out; no growth from 40 % (nothing appears from nearly nothing).
                    .transition(.opacity)
            }
        }
        .frame(width: SwiftlyPlanMetric.indicator, height: SwiftlyPlanMetric.indicator)
        .accessibilityHidden(true)
    }

    // MARK: Tip

    private var tip: some View {
        Button { action?() } label: {
            ZStack {
                if let price {
                    Text(verbatim: price)
                        .partText(SwiftlyLookType.labelStrong)
                        .monospacedDigit()
                        .foregroundStyle(chosen ? colors.text : colors.text.opacity(SwiftlyTokens.State.planLabelDim))
                        .lineLimit(1)
                        .minimumScaleFactor(0.8)
                } else {
                    SwiftlySkeletonBar(width: SwiftlyPlanMetric.skeletonTip.width, height: SwiftlyPlanMetric.skeletonTip.height)
                }
            }
            .frame(maxWidth: .infinity, minHeight: SwiftlyPlanMetric.tipHeight)
            .background(colors.surface, in: Capsule())
            .overlay { Capsule().strokeBorder(colors.accent, lineWidth: chosen ? SwiftlyPlanMetric.ringWidth : 0) }
            .contentShape(Capsule())
        }
        .buttonStyle(SwiftlyTileButtonStyle())
        .accessibilityLabel((accessibility ?? Text(verbatim: "")) + Text(verbatim: ", \(price ?? "")"))
        .accessibilityAddTraits(chosen ? [.isButton, .isSelected] : .isButton)
    }

    // MARK: Problem

    private var problem: some View {
        let shape = RoundedRectangle(cornerRadius: SwiftlyPlanMetric.tileRadius, style: .continuous)
        return HStack(spacing: SwiftlyPlanMetric.problemGap) {
            lookIf(glyph) {
                $0.partFont(SwiftlyLookType.glyph(SwiftlyPlanMetric.problemGlyph))
                    .foregroundStyle(colors.quiet)
                    .frame(width: SwiftlyPlanMetric.problemGlyphField, height: SwiftlyPlanMetric.problemGlyphField)
                    .accessibilityHidden(true)
            }
            VStack(alignment: .leading, spacing: SwiftlyPlanMetric.problemCaptionGap) {
                lookIf(title) { $0.partText(SwiftlyLookType.bodyStrong).foregroundStyle(colors.text) }
                lookIf(detail) { $0.partText(SwiftlyLookType.caption).foregroundStyle(colors.veryQuiet) }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            Button { action?() } label: {
                lookIf(retryTitle) {
                    $0.partText(SwiftlyLookType.labelStrong)
                        .foregroundStyle(colors.text)
                        .padding(.horizontal, SwiftlyPlanMetric.retryPadH)
                        .frame(minHeight: SwiftlyPlanMetric.retryHeight)
                        .background(colors.raised, in: Capsule())
                        .frame(minHeight: SwiftlyTokens.Size.controlHeight)
                        .contentShape(Rectangle())
                }
            }
            .buttonStyle(SwiftlyTileButtonStyle())
            .accessibilityLabel(retryLabel ?? Text(verbatim: ""))
        }
        .padding(.vertical, SwiftlyPlanMetric.problemPadV)
        .padding(.leading, SwiftlyPlanMetric.problemPadLeading)
        .padding(.trailing, SwiftlyPlanMetric.problemPadTrailing)
        .background(colors.surface, in: shape)
        .accessibilityElement(children: .contain)
    }

    // MARK: Status

    private var status: some View {
        let shape = RoundedRectangle(cornerRadius: SwiftlyTokens.Radius.area, style: .continuous)
        return HStack(spacing: SwiftlyPlanMetric.statusPad) {
            SwiftlyLookGlow(glyph: glyph, size: SwiftlyPlanMetric.statusDisc, glyphSize: SwiftlyPlanMetric.statusGlyph,
                            colors: colors)
            VStack(alignment: .leading, spacing: SwiftlyPlanMetric.statusLineGap) {
                lookIf(title) { $0.partText(SwiftlyLookType.heading).foregroundStyle(colors.text) }
                lookIf(detail) {
                    $0.partText(SwiftlyLookType.caption).foregroundStyle(colors.quiet)
                        .fixedSize(horizontal: false, vertical: true)
                }
            }
            Spacer(minLength: 0)
        }
        .padding(SwiftlyPlanMetric.statusPad)
        .background {
            shape.fill(colors.surface)
                .overlay {
                    shape.fill(RadialGradient(colors: [colors.accent.opacity(SwiftlyTokens.State.planGlow), colors.accent.opacity(0)],
                                              center: .topLeading, startRadius: 0, endRadius: 220))
                }
        }
        .accessibilityElement(children: .combine)
    }

    // MARK: Fact

    private var fact: some View {
        HStack(alignment: .top, spacing: SwiftlyPlanMetric.introFactsGap) {
            lookIf(glyph) {
                $0.partFont(SwiftlyLookType.glyph(SwiftlyPlanMetric.factGlyph, weight: .semibold))
                    .foregroundStyle(chosen ? colors.accent : colors.text)
                    .frame(width: SwiftlyPlanMetric.factField, height: SwiftlyPlanMetric.factField)
                    .background(colors.raised, in: RoundedRectangle(cornerRadius: SwiftlyTokens.Radius.small, style: .continuous))
                    .accessibilityHidden(true)
            }
            lookIf(title) {
                $0.partText(SwiftlyLookType.body)
                    .foregroundStyle(colors.text)
                    .fixedSize(horizontal: false, vertical: true)
                    .padding(.top, SwiftlyPlanMetric.factTextTop)
            }
        }
    }

    // MARK: Ask

    private var ask: some View {
        VStack(alignment: .leading, spacing: 0) {
            HStack(alignment: .top, spacing: SwiftlyPlanMetric.askGap) {
                VStack(alignment: .leading, spacing: SwiftlyPlanMetric.askLineGap) { text }
                    .fixedSize(horizontal: false, vertical: true)
                Spacer(minLength: 0)
            }
            HStack(spacing: SwiftlyPlanMetric.askButtonsGap) { actions }
                .padding(.top, SwiftlyPlanMetric.askButtonsTop)
        }
        .padding(SwiftlyPlanMetric.askPad)
        .background(colors.surface, in: RoundedRectangle(cornerRadius: SwiftlyTokens.Radius.card, style: .continuous))
    }
}

/// The three dots after "Waiting for the App Store": they light up one after the other.
public struct SwiftlyWaitingDots: View {
    private let reduced: Bool
    public init(reduced: Bool) { self.reduced = reduced }

    public var body: some View {
        TimelineView(.animation(minimumInterval: 1 / 30, paused: reduced)) { context in
            let time = context.date.timeIntervalSinceReferenceDate
            HStack(spacing: SwiftlyTokens.Spacing.xs) {
                ForEach(0..<3, id: \.self) { index in
                    Circle()
                        .frame(width: SwiftlyPlanMetric.dot, height: SwiftlyPlanMetric.dot)
                        .opacity(SwiftlyPlanMetric.dotOpacity(index: index, time: time, reduced: reduced))
                }
            }
        }
        .accessibilityHidden(true)
    }
}
